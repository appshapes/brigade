// A board at Trello as it would look here (work items 758 and 765): how it is found, the words for what does not come, who is who, where a
// list goes, that nothing on the page can be opened or moved, and how one press brings it and another lets go of it (work item 759).

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import { arriving, canBeNew, differences, goals, hueOf, isMatched, listsOf, numbersOf, sent, shownOf, whoIsWho } from "../src/core/look.ts";
import type { LeftThere, ListThere, LookAnswer, PersonThere, StayThere } from "../src/shapes.ts";
import type { LookName } from "../standin/look.ts";
import { happened } from "../src/core/followed.ts";
import { ago, noBoardYet, troubleSaid } from "../src/core/from-trello.ts";
import { elsewhere, TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, card, dialog, KINDS, looked, Session, stopsTheClock, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const examples = JSON.parse(await readFile(join(import.meta.dirname, "../examples/look.json"), "utf8")) as { answers: { result: LookAnswer } }[];
const [empty, work, , open] = examples.map(({ answers }) => answers.result) as [LookAnswer, LookAnswer, LookAnswer, LookAnswer];
const said = (beside: LookAnswer["beside"]) => differences(beside).map(({ what, then }) => `${what} ${then}`);
const left = (...left: Partial<LeftThere>[]): LookAnswer["beside"] => ({ ...empty.beside, left: left.map((one) => ({ why: "files", board: "Ferry app", count: 1, ...one })) });

test("what does not come is said with its card and its reason, and by how many there are", () => {
  assert.deepEqual(said(empty.beside), [
    "One card with a password. “Test shop login” comes, and what looks like a password in it stays on Trello.",
    "Files stay on Trello. A card that has some says so, with a link.",
    "Due dates become a line under the text.",
    "Checklists stand under the text, with what is ticked.",
    "2 comments by Per Holm, who is not on the Trello board. They stay on Trello.",
    "27 archived cards. They stay on Trello. Once the board is here, you can bring them too.",
  ]);
  assert.equal(said(open.beside)[0], "One long title. Card 604 has one of 365 characters. It is cut here, and stands whole under the text.");
  const card = (card: number, title: string, count = 1): Partial<LeftThere> => ({ why: "password", card, title, count });
  assert.deepEqual(said(left(card(1, "A", 2))), ["One card with a password. “A” comes, and what looks like a password in it stays on Trello."]);
  assert.deepEqual(said(left(card(1, "A"), card(2, "B"), card(3, "C"), card(4, "D"))), ["4 cards with a password. “A”, “B” and 2 other cards come, and what looks like a password in them stays on Trello."]);
  assert.deepEqual(said(left({ why: "too_many_on_card", card: 12, count: 10 })), ["10 people of card 12 are not named here, because there is no room for so many on one. Those names stay on Trello."]);
  assert.deepEqual(said(left({ why: "unread", card: 12 })), ["One card could not be read. Card 12 comes with its number alone. Its text stays on Trello."]);
  assert.deepEqual(said(left({ why: "unread", card: 12 }, { why: "unread", card: 14 })), ["2 cards could not be read. Card 12 and Card 14 come with their numbers alone. Their texts stay on Trello."]);
  assert.deepEqual(said(left({ why: "unassigned", name: "Ana Holm", count: 2 })), ["2 cards of Ana Holm are nobody’s here, because that person does not come along."]);
  assert.deepEqual(said(left({ why: "unassigned", name: "Ana Holm" }, { why: "unassigned", name: "Per Aas" })), ["2 cards of Ana Holm and Per Aas are nobody’s here, because those people do not come along."]);
  assert.deepEqual(said(left({ why: "strangers", name: "Per" }, { why: "strangers", name: "Ana", count: 1200 })), ["1,201 comments by Per and Ana, who are not on the Trello board. They stay on Trello."]);
  assert.deepEqual(said(left({ why: "missing_comments", card: 4, count: 2 })), ["2 comments did not come. Trello counts them on card 4 and does not hand them out."]);
  assert.deepEqual(said(left({ why: "archived_cards" }, { why: "lines" })), ["One archived card. It stays on Trello. Once the board is here, you can bring it too.", "One separator between cards. It stays on Trello."]);
  assert.deepEqual(said(left({ why: "link_password", card: 12 }, { why: "odd_links", card: 12 })), ["One link on card 12 has a password in its address. It stays on Trello.", "One link on card 12 does not lead to a web page. It stays on Trello."]);
  assert.deepEqual(said(left({ why: "link_password", card: 12, count: 2 }, { why: "link_password", card: 14 })), ["3 links have a password in their address. They stay on Trello."]);
  assert.deepEqual(said(left({ why: "too_many_links", card: 12, count: 3 })), ["3 links on a card that has more than 50. A work item takes up to 50, so they stay on Trello."]);
  assert.deepEqual(differences(left({ why: "checklists", count: 2 }, { why: "archived_cards" }), { what: "2 links", then: "come as links." }).map(({ what }) => what), ["Checklists", "2 links", "One archived card."]);
  assert.deepEqual(said({ ...left(), boards: [{ ...empty.beside.boards[0]!, uses: ["votes", "stickers"] }] }), ["With no place here: votes and stickers. All of that stays on Trello."]);
  assert.deepEqual(said(left({ why: "our_lists", of: ["ferry-7Q2K"] })), ["One list with a name from Brigade. “ferry-7Q2K” only shows whose the board is. It stays on Trello, and can be archived there."]);
  assert.deepEqual(said(left({ why: "our_lists", of: ["ferry-7Q2K", "harbour-2A3Z"], count: 2 })), ["2 lists with a name from Brigade. “ferry-7Q2K” and “harbour-2A3Z” only show whose the board is. They stay on Trello, and can be archived there."]);
  // Every reason of the server has words, or a part of its own.
  const WHYS: Record<LeftThere["why"], true> = {
    closed_board: true, other_workspace: true, too_many_cards: true, empty_lists: true, joined_lists: true, cut_list: true, our_lists: true, too_many_people: true, long_title: true, password: true, long_text: true, unassigned: true, unread: true, too_many_on_card: true, missing_labels: true, checklists: true, empty_checklists: true,
    long_ticks: true, too_many_labels: true, changed_label: true, files: true, link_password: true, odd_links: true, too_many_links: true, due_dates: true, strangers: true, old_comments: true, missing_comments: true, comments_no_person: true, comments_for_some: true, own_comments: true, archived_cards: true,
    lines: true, mirrors: true, links: true, templates: true,
  };
  for (const why of Object.keys(WHYS) as LeftThere["why"][]) for (const many of [1, 2]) {
    const of = left(...Array.from({ length: many }, (_, at) => ({ why, name: `N${at}`, title: `T${at}`, card: at + 1, count: many, of: ["O"] })));
    const words = [...said(of), ...(listsOf(of, empty.board)?.said ?? []).map(({ what, then }) => `${what} ${then}`)];
    assert.ok(words.length > 0, why);
    for (const one of words) assert.doesNotMatch(one, /undefined|NaN/, why);
  }
});

test("where the numbers of new work begin is said, and what becomes of a card whose number work here has", () => {
  const items = work.board.items;
  const of = (its: Partial<LookAnswer["beside"]>, theirs: (number | undefined)[] = []) =>
    numbersOf({ ...work.beside, ...its }, { items: items.map(({ number_there: _, ...item }, at) => ({ ...item, ...(theirs[at] && { number_there: theirs[at] }) })) }).map(({ what, then }) => `${what} ${then}`);
  assert.equal(work.beside.numbers_from, 10_001);
  assert.deepEqual(of({}), ["New numbers from 10001 on for work that is made here. The cards keep theirs, so from then on no number is given twice."]);
  assert.deepEqual(of({}, [1]), ["New numbers from 10001 on for work that is made here, so from then on no number is given twice. 1 card gets another number, because work here has its number already. Searching for the old one finds it too."]);
  assert.deepEqual(of({}, [1, 2]), ["New numbers from 10001 on for work that is made here, so from then on no number is given twice. 2 cards get another number, because work here has theirs already. Searching for the old one finds them too."]);
  assert.deepEqual(of({ numbers_anew: true }, [1, 2]), ["Its cards get new numbers, because another board from Trello is here, and no number is given twice. Searching for a card’s number on Trello finds it too."]);
  const { numbers_from: _, ...none } = work.beside;
  assert.deepEqual(numbersOf(none, work.board), []);
  const [one] = work.beside.boards;
  assert.deepEqual(of({ numbers_anew: true, boards: [one!, { ...one!, id: "b2" }] }, [1, 2]), ["New numbers. Each board on Trello counts its own cards from 1. Here a card gets a number of its own, and searching for the old one finds it too."]);
});

test("the lists that are one here, and those that do not come, are named", () => {
  assert.equal(listsOf(empty.beside, empty.board), undefined);
  assert.deepEqual(listsOf(open.beside, open.board), {
    title: "30 lists there, 24 here", isOver: true, isJoined: true,
    said: [{ what: "4 empty lists", then: "do not come." }, { what: "Done 2024, Done 2025 and Done 2026", then: "become one list, Done." }],
  });
  // Every card stands in a list that is drawn, and a list of the team's own that nothing goes to is not.
  for (const { board, beside } of [empty, work, open]) assert.equal(arriving(shownOf(board), beside).reduce((sum, { items }) => sum + items.length, 0), board.items.length);
  assert.deepEqual(arriving(shownOf(work.board), work.beside).map(({ list }) => list.name), ["Ideas", "Todo", "Doing", "Review", "Done"]);
});

test("one list that a full board has no room for is said in one, with the reason", () => {
  const full = { ...work.board, lists: Array.from({ length: 24 }, (_, at) => ({ key: `our-${at}`, name: `Our ${at}` })) };
  const one = { ...work.beside, lists: [{ board: "b", id: "l", name: "Foo", cards: 1, to: "our-0", by: "place" as const }], left: [{ why: "joined_lists" as const, board: "Ferry app", name: "Our 0", of: ["Foo"], count: 1 }] };
  assert.deepEqual(listsOf(one, full), { title: "One list there, 1 here", isOver: true, isJoined: true, said: [{ what: "Foo", then: "goes to Our 0." }] });
  // And none can be made there, as none can beside one of the same name.
  assert.equal(canBeNew(full, one, one.lists[0]!), false);
  assert.deepEqual(work.beside.lists.map((list) => canBeNew(work.board, work.beside, list)), [true, true, true, true, false]);
  // One that shares its list with another is offered one of its own where its name is free, and else nothing that would change nothing.
  const shares = { ...work.beside, lists: [{ id: "a", named: true as const }, { id: "b" }].map((list) => ({ board: "b", name: list.id, cards: 1, to: "a", new: true as const, ...list })) };
  assert.deepEqual(shares.lists.map((list) => canBeNew(work.board, shares, list)), [false, true]);
});

test("a list goes with one that is there for itself, and not with one that the server put beside it", () => {
  const lists = [{ id: "b", by: "place" as const }, { id: "a" }, { id: "c", to: "other" }].map((list) => ({ board: "b", name: list.id, cards: 1, to: "doing", new: true as const, ...list }));
  const board = { ...empty.board, lists: [{ key: "doing", name: "Doing" }] };
  assert.deepEqual(goals(board, { ...empty.beside, lists }, lists[2]!, {}).map(({ goes }) => goes), [{ with: "a" }]);
});

test("one list that is sent somewhere takes no other with it", () => {
  const board = { lists: ["doing", "done"].map((key) => ({ key, name: key })) };
  const its = (...lists: Partial<ListThere>[]) => ({ board, beside: { lists: lists.map((list) => ({ board: "b", name: list.id!, cards: 1, to: "a", new: true as const, ...list }) as ListThere) } });
  const lists = its({ id: "a" }, { id: "b" }, { id: "c" }, { id: "d", to: "doing" }, { id: "e", to: "e" });
  // Two went with the list of a third. It leaves, and they stay together.
  const chosen = { b: { with: "a" }, c: { with: "a" }, d: { to: "doing" } };
  assert.deepEqual(sent(lists, chosen, "a", { to: "doing" }), { a: { to: "doing" }, b: "new", c: { with: "b" }, d: { to: "doing" } });
  assert.deepEqual(sent(lists, chosen, "a", { with: "e" }), { a: { with: "e" }, b: "new", c: { with: "b" }, d: { to: "doing" } });
  // It has its own already, so nothing leaves.
  assert.deepEqual(sent(lists, chosen, "a", "new"), { ...chosen, a: "new" });
  assert.deepEqual(sent(lists, chosen, "b", { to: "done" }), { ...chosen, b: { to: "done" } });
  assert.deepEqual(sent(lists, {}, "a", { to: "done" }), { a: { to: "done" } });
  // The list that they get is that of one whose name nothing here has. Without one, each goes where it went by itself.
  const taken = its({ id: "a" }, { id: "b", named: true }, { id: "c" });
  assert.deepEqual(sent(taken, { b: { with: "a" }, c: { with: "a" } }, "a", { to: "doing" }), { a: { to: "doing" }, b: { with: "c" }, c: "new" });
  assert.deepEqual(sent(its({ id: "a" }, { id: "b", named: true }), { b: { with: "a" } }, "a", { to: "doing" }), { a: { to: "doing" }, b: "new" });
  // Another of the same name is in it still, so they stay with that one.
  const two = its({ id: "a", name: "Backlog", named: true }, { id: "a2", name: "Backlog", named: true, by: "name" }, { id: "b" });
  assert.deepEqual(sent(two, { b: { with: "a" } }, "a", { to: "doing" }), { a: { to: "doing" }, b: { with: "a2" } });
  assert.deepEqual(sent(two, { a2: "new", b: { with: "a" } }, "a", { to: "doing" }), { a: { to: "doing" }, a2: "new", b: { with: "a2" } });
  // It was sent there itself, and is the one that the list has its name from now, however that is written.
  const alike = its({ id: "a", name: "Backlog", named: true }, { id: "b" }, { id: "a2", name: "backlog!", named: true });
  assert.deepEqual(sent(alike, { a2: { with: "a" }, b: { with: "a" } }, "a", { to: "doing" }), { a: { to: "doing" }, a2: "new", b: { with: "a2" } });
  // Two quick presses: the one that it is sent to has left, which the page does not show yet.
  assert.deepEqual(sent(lists, { a: { to: "done" } }, "e", { with: "a" }), { a: { to: "done" }, e: { to: "done" } });
  assert.deepEqual(sent(lists, { a: { with: "e" } }, "e", { with: "a" }), { a: { with: "e" }, e: "new" });
  // One that was sent to a list that the team has no more is where it was.
  assert.deepEqual(sent(lists, { a: { to: "gone" } }, "e", { with: "a" }), { a: { to: "gone" }, e: { with: "a" } });
});

test("what happened to a board is said with how many work items there are, where there are any", () => {
  const all = (["came", "came_again", "let_go"] as const).flatMap((is) => [0, 1, 1200].map((items) => happened({ is, items })));
  assert.deepEqual(all, [
    "brought it here", "brought it here · 1 work item", "brought it here · 1,200 work items",
    "brought it here again", "brought it here again · 1 work item", "brought it here again · 1,200 work items",
    "let go of it", "let go of it · 1 work item stays here", "let go of it · 1,200 work items stay here",
  ]);
  // A word of a later server is no line, and not half of one.
  assert.equal(happened({ is: "of tomorrow" as "came", items: 1 }), undefined);
});

test("no name is more than a name", () => {
  for (const name of ["constructor", "toString", "valueOf", "__proto__"]) assert.equal(hueOf(name), undefined);
});

test("a list goes to one of the team's, or with another one that comes", () => {
  assert.deepEqual([isMatched(empty.beside, {}), isMatched(work.beside, {})], [false, true]);
  const [ideas, next] = work.beside.lists;
  assert.deepEqual(goals(work.board, work.beside, ideas!, {}).map(({ goes }) => goes), [{ to: "todo" }, { to: "doing" }, { to: "review" }, { to: "done" }]);
  assert.deepEqual(goals(work.board, work.beside, next!, {})[0], { list: { key: "ideas", name: "Ideas" }, goes: { with: ideas!.id } });
  // On a board that is empty every list is made for one there, also "Done", which the board has now under the same key.
  assert.ok(goals(empty.board, empty.beside, empty.beside.lists[0]!, {}).every(({ goes }) => "with" in goes));
});

test("people are called by their first names, and by the whole where two would be alike", () => {
  const you = "00000000000000c1";
  assert.deepEqual(whoIsWho(empty.beside, you, true), {
    same: "Dana and Sam have the same names here and there. Change it if it is somebody else.",
    others: "Jonas and Mira come along as people of the board. They cannot open it until you invite them.",
  });
  const person = (name: string, here: boolean): PersonThere => ({ id: name, name, shown: name, username: "", person_id: name, here, ...(here && { guessed: true as const }) });
  const who = (...people: PersonThere[]) => whoIsWho({ ...empty.beside, people }, you, false);
  assert.deepEqual(who(person("Dana Reed", true), person("Dana Holt", false)), {
    same: "Dana Reed has the same name here and there. Change it if it is somebody else.",
    others: "Dana Holt comes along as a person of the board. They cannot open it until they are invited.",
  });
  assert.equal(who({ ...person("Mira Lund", false), id: "1", username: "miralund" }, { ...person("Mira Lund", false), id: "2", username: "mira.lund" }).others,
    "Mira Lund (miralund) and Mira Lund (mira.lund) come along as people of the board. They cannot open it until they are invited.");
  assert.match(who(...["A", "B", "C", "D"].map((name) => person(name, true))).same!, /^4 people have the same names/);
  assert.deepEqual([hueOf("green"), hueOf("green_dark"), hueOf("black")], [150, 150, undefined]);
});

test("while a board is waited for, how long it is, and what may be the reason, is said", () => {
  const none = { mail_address: "brigade@ferry.example", is_alone: true, boards: [] };
  assert.deepEqual([-3, 0.4, 1, 59, 60, 7200, 200_000].map((seconds) => ago(seconds * 1000)), ["just now", "just now", "1 second ago", "59 seconds ago", "1 minute ago", "2 hours ago", "2 days ago"]);
  assert.deepEqual(noBoardYet(none, 4, 0), ["Nothing new yet, seen 4 seconds ago.", "It shows up here by itself."]);
  assert.equal(noBoardYet(none, undefined, 0)[0], "Nothing new yet.");
  assert.equal(noBoardYet({ ...none, word: "ferry-7Q2K" }, 4, 0)[0], "No such list yet, seen 4 seconds ago.");
  assert.equal(noBoardYet(none, 4, 5.5 * 60_000)[0], "Nothing new for 5 minutes now, seen 4 seconds ago.");
  assert.match(noBoardYet(none, 4, 5.5 * 60_000)[1], /^Did Trello refuse the address\?/);
  assert.deepEqual(troubleSaid("down", 90), ["Trello does not answer at the moment. It last did 1 minute ago.", "This page goes on looking."]);
});

const its = (page: Page) => page.locator(".look");
const head = (page: Page, key: string) => page.locator(`[data-list="${key}"] h2`);
const choose = async (page: Page, of: string, to: string) => {
  await its(page).getByRole("button", { name: of }).click();
  await dialog(page).getByRole("option", { name: to }).click();
};

for (const name of BROWSERS) describe(`the look at a Trello board, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  /** The team's owner looks, and Trello is on. */
  async function owned(look: LookName = "empty") {
    const on = await Session.start({ browser });
    on.server.switches.trials.set(`${TEAMS.ours} trello`, "everybody");
    Object.assign(on.server.switches, { look, owns: true });
    return on;
  }
  const bring = async (page: Page) => {
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("Bring a board from Trello");
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("heading", { name: "Bring Trello here" }).waitFor();
  };

  async function start(look: LookName = "empty", stay: StayThere[] = []) {
    const on = await owned(look);
    on.server.switches.stay = stay;
    // Two who are here have the names that two have there.
    for (const full of ["Dana Whitfield", "Sam Okafor"]) on.board().people.find(({ name }) => name.startsWith(full.split(" ")[0]!.toLowerCase()))!.name = full;
    const page = await on.open(`trello?board=${THERE.id}`);
    await its(page).getByRole("heading", { level: 2 }).waitFor();
    return { on, page };
  }

  test("two of one name there are told apart before their board is brought", async () => {
    const on = await owned();
    try {
      await on.page.route("**/look", async (route) => {
        const response = await route.fetch();
        const said = (await response.json()) as { result: LookAnswer };
        const alike = said.result.beside.people.filter(({ name }) => ["Mira Lund", "Jonas Beck"].includes(name));
        // One of them is somebody of the team, who has the name alone here.
        Object.assign(alike[0]!, { name: "Mira Lund", shown: "Mira Lund", username: "miralund", here: true, person_id: on.board().people[0]!.id });
        Object.assign(alike[1]!, { name: "Mira Lund (mira.lund)", shown: "Mira Lund", username: "mira.lund" });
        await route.fulfill({ response, json: said });
      });
      const page = await on.open(`trello?board=${THERE.id}`);
      for (const username of ["miralund", "mira.lund"]) {
        const row = its(page).getByRole("listitem").filter({ hasText: `Mira Lund, @${username}` });
        await row.getByRole("button", { name: `Who Mira Lund (${username}) is` }).waitFor();
      }
      await its(page).getByText(/^Mira Lund \(mira\.lund\) comes along/).waitFor();
      // Whoever shares the name with nobody has it alone.
      await its(page).getByRole("button", { name: "Who Kim Ortiz is" }).waitFor();
    } finally {
      await on.end();
    }
  });

  test("that who somebody is can be changed later is said, whoever they are", async () => {
    const { on, page } = await start();
    try {
      const later = its(page).getByText("You can change this later on the page Trello.");
      await later.waitFor();
      assert.equal(await its(page).getByText("This cannot be undone.").count(), 0, "nobody of them came before");
      for (const name of ["Kim Ortiz", "Dana Whitfield", "Sam Okafor"]) await choose(page, `Who ${name} is`, "Not in the team");
      await later.waitFor();
      await choose(page, "Who Jonas Beck is", "pat");
      await later.waitFor();
    } finally {
      await on.end();
    }
  });

  test("it is drawn as the board is, and nothing on it can be pressed or moved", async () => {
    const { on, page } = await start();
    try {
      await page.getByText("22 cards. None of them is on the board yet.").waitFor();
      await its(page).getByText("Dana and Sam have the same names here and there.").waitFor();
      assert.deepEqual(await page.locator(".column h2").allTextContents(), ["Ideas 6", "Next up 6", "In progress 3", "Waiting for review 2", "Done 5"]);
      const cards = page.locator(".board[data-look] .card");
      assert.match(await cards.first().innerText(), /12[\s\S]+Show the café's menu on the crossing page/);
      assert.equal(await page.locator(".board[data-look] :is(a, button, input)").count(), 0);
      assert.equal(await cards.first().evaluate((card) => getComputedStyle(card).cursor), "auto");
      assert.ok(!(await page.getByRole("button", { name: "New work item" }).isVisible()));
      // Nobody brings it with a key that was meant for something else.
      assert.notEqual(await page.evaluate(() => document.activeElement?.textContent), "Bring it here");
      await its(page).getByRole("button", { name: "Not now" }).click();
      await page.waitForURL(/\/board$/);
      assert.deepEqual([on.server.asked.get("act") ?? 0, on.server.asked.get("bring") ?? 0], [0, 0]);
    } finally {
      await on.end();
    }
  });

  const side = (page: Page) => page.locator(".side").getByRole("link", { name: "Trello" });
  const comes = (page: Page) => its(page).getByRole("button", { name: "Bring it here" }).click();

  test("whether files come too is chosen with the board, and off for the team it says how they could", async () => {
    // Two of them begin with the same words, "1 file".
    const { on, page } = await start("empty", [{ why: "harmful", count: 1, size: 9 }, { why: "no_size", count: 1, size: 0 }]);
    try {
      const its = page.locator(".look");
      const files = its.getByRole("region", { name: "Files come too" });
      await files.getByText("3 files from its open cards, 465 KB together. They come after the cards.").waitFor();
      await files.getByText(/1 file is too large\. It has 31 MB/).waitFor();
      await files.getByText(/1 file by somebody who is not on the Trello board/).waitFor();
      await files.getByText(/3 links come as links\. 2 of them lead to cards of this board/).waitFor();
      await its.getByText(/one that is removed there is removed here too/).waitFor();
      assert.equal(await its.getByText(/A card that has some says so/).count(), 0);
      await files.getByRole("switch", { name: /^Files come too/ }).click();
      await files.getByText("3 files stay on Trello. You can let them come later, on the page Trello.").waitFor();
      assert.equal(await files.getByText(/is too large/).count(), 0);
      assert.equal(await its.getByText(/one that is removed there/).count(), 0);
      const lines = files.getByRole("listitem");
      assert.match((await lines.allInnerTexts()).join("; "), /^3 links come as links\.[^;]+$/);
      await files.getByRole("switch", { name: /^Files come too/ }).click();
      await files.getByText(/1 file is too large/).waitFor();
      const says = await lines.allInnerTexts();
      assert.deepEqual([says.length, new Set(says).size], [5, 5]);
    } finally {
      await on.end();
    }
    const off = await start("work");
    try {
      const its = off.page.locator(".look");
      await its.getByText(/They can come once “Files” is on for your team\./).waitFor();
      assert.equal(await its.getByRole("switch").count(), 0);
      await its.getByRole("link", { name: "Turn it on" }).click();
      await off.page.getByRole("heading", { name: "In trial" }).waitFor();
    } finally {
      await off.on.end();
    }
  });

  test("one press brings it, with what was chosen, and it is let go of again", async () => {
    const { on, page } = await start();
    try {
      const { brings } = on.server.switches;
      Object.assign(brings, { cards: 5, every: 60, stopsAt: 10 });
      const had = on.board().held.size;
      await choose(page, "Who Dana Whitfield is", "Not in the team");
      const readers = await its(page).getByText(/^All \d+ people in .+ and their coding sessions/).innerText();
      assert.equal(await side(page).count(), 0);
      await its(page).getByText("what changes there changes here").waitFor();
      await comes(page);
      await page.waitForURL(/\/board$/);
      // It fills up while somebody watches, and what is there is a work item like any other.
      const bar = page.locator(".state-bar").filter({ hasText: "Ferry app is on its way from Trello." });
      await bar.getByText("10 of 22 cards are here.").waitFor();
      assert.equal(on.server.switches.answers?.files, true, "the switch that was left on was the owner's word");
      brings.stopsAt = undefined;
      await page.locator(".told").getByText("Ferry app is here, with 22 cards. Its 27 archived cards are on Trello still.").waitFor();
      await bar.waitFor({ state: "detached" });
      assert.equal(on.board().held.size, had + 22);
      const { whole } = [...on.board().held.values()].find(({ whole }) => whole.title === "Show the café's menu on the crossing page")!;
      await card(page, whole.id).waitFor();
      assert.ok(on.board().people.some(({ name, not_here }) => name === "Dana Whitfield" && not_here));
      // What is told stays until somebody puts it away.
      await page.locator(".told").getByRole("button", { name: "Put this away" }).click();

      await side(page).click();
      const page_ = page.locator(".page.trello");
      await page_.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      await page_.getByText(/^Read from Trello (just now|\d+ seconds ago)\. Nothing has changed there since it came\.$/).waitFor();
      await page_.getByText(/^You brought it here on .+, from the workspace Strait Ferries\. 22 work items are from it\. Work made here is numbered from 10001 on, and a card keeps its number from Trello\.$/).waitFor();
      // Work here had the number of one of them, or another board was here when it came.
      on.server.switches.stands = { renumbered: 1 };
      await on.open("trello");
      await page_.getByText(/22 work items are from it\. .+, and a card keeps its number from Trello where nothing here had it\.$/).waitFor();
      on.server.switches.stands = { anew: true };
      await on.open("trello");
      await page_.getByText(/22 work items are from it, with new numbers\.$/).waitFor();
      on.server.switches.stands = {};
      await on.open("trello");
      assert.equal(await page_.getByRole("link", { name: "Open it on Trello" }).getAttribute("rel"), "noopener noreferrer");
      // One that is here is looked at as it is.
      await on.open(`trello?board=${THERE.id}`);
      await page.waitForURL(/\/trello$/);

      const asks = page_.getByRole("button", { name: "Let go of it…" });
      await asks.click();
      await dialog(page).getByText("All 22 work items stay here, with their comments and their numbers, and nothing on Trello changes.").waitFor();
      // Whoever only presses Enter keeps it.
      await page.keyboard.press("Enter");
      await dialog(page).waitFor({ state: "detached" });
      assert.equal(on.server.asked.get("let-go") ?? 0, 0);
      await asks.click();
      await dialog(page).getByRole("button", { name: "Let go of it" }).click();
      await page_.getByText("22 work items here are from one that this team has let go of.").waitFor();
      await side(page).waitFor({ state: "detached" });
      assert.equal(on.board().held.size, had + 22);
      // Whoever came along cannot open the board, and is none of those who read it.
      await on.open(`trello?board=${THERE.id}`);
      assert.equal(await its(page).getByText(/^All \d+ people in .+ and their coding sessions/).innerText(), readers);
    } finally {
      await on.end();
    }
  });

  test("nothing of it is news on anybody's Home", async () => {
    const { on, page } = await start();
    try {
      await on.open("home");
      await page.getByRole("region", { name: "What changed" }).waitFor();
      await looked(page);
      on.server.switches.brings.cards = 22;
      await on.open(`trello?board=${THERE.id}`);
      await comes(page);
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      // The board has one line, for whoever brought it too, and none of what came has one.
      const all = [...on.board().held.values()].map(({ whole }) => whole);
      const theirs = all.filter((one) => one.elsewhere);
      const came_at = new Date().toISOString();
      for (const whole of theirs) whole.updated_at = came_at;
      await until(async () => new Date().toISOString() > came_at, "the next is later");
      const other = all.find((one) => !one.elsewhere && !one.kind && one.stands === "lists")!;
      elsewhere(on.board(), { do: "comment", id: other.id, text: "This is new." });
      const part = page.getByRole("region", { name: "What changed" });
      const [lines, line] = [part.locator("[data-id]"), part.getByRole("link", { name: /^\S* ?Ferry app, from Trello/ })];
      const own = await on.open("home");
      await lines.filter({ hasText: "This is new." }).locator(".fresh-dot").waitFor();
      await line.getByText(/brought it here · 22 work items$/).waitFor();
      assert.equal(await line.locator(".fresh-dot").count(), 0, "it is no news to whoever brought it");
      assert.equal(await lines.filter({ hasText: "on Trello" }).count(), 0);
      // One of them has a line from its first change here on.
      elsewhere(on.board(), { do: "comment", id: theirs[3]!.id, text: "Ours now." });
      await lines.filter({ hasText: "Ours now." }).waitFor();
      assert.equal(await part.locator("li").filter({ hasText: theirs[3]!.title }).count(), 1);
      await line.click();
      await own.waitForURL(/\/trello$/);

      // Let go of, the same line says so.
      await page.getByRole("button", { name: "Let go of it…" }).click();
      await dialog(page).getByRole("button", { name: "Let go of it" }).click();
      await page.getByText("No board from Trello comes here.").waitFor();
      await on.open("home");
      await line.getByText(/let go of it · 22 work items stay here$/).waitFor();
      assert.equal(await line.count(), 1);
      assert.equal(await part.locator("li").count(), 10);
      // For whoever has Trello off the line is gone, and nothing that came takes its place.
      on.server.switches.trials.delete(`${TEAMS.ours} trello`);
      await on.open("home");
      await lines.filter({ hasText: "Ours now." }).waitFor();
      assert.equal(await line.count(), 0);
      assert.equal(await lines.filter({ hasText: "on Trello" }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("one that the server has not any more is read again, and looked at before it comes", async () => {
    const { on, page } = await start();
    try {
      on.server.switches.forgets = true;
      await comes(page);
      await its(page).getByRole("alert").getByText("Look at it once more, and then bring it.").waitFor();
      assert.ok(!(await its(page).getByRole("alert").innerText()).includes("Nothing was changed"));
      await until(async () => (await its(page).getByRole("button", { name: "Bring it here" }).getAttribute("aria-disabled")) === "false", "it can be brought");
      assert.equal([...on.board().held.values()].filter(({ whole }) => whole.elsewhere).length, 0);
      await comes(page);
      await page.waitForURL(/\/board$/);
      await page.locator(".told").getByText("Ferry app is here").waitFor();
    } finally {
      await on.end();
    }
  });

  test("one that cannot come any more as it was shown is drawn anew, and looked at before it comes", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      const wasShown = page.waitForResponse("**/look");
      await choose(page, "Who Mira Lund is", "pat");
      const { result } = (await (await wasShown).json()) as { result: LookAnswer };
      switches.listsChange = () => undefined;
      const alert = its(page).getByRole("alert");
      // The button stays in sight at the end of the text, on a phone too, and what came of a press is brought into sight.
      await page.setViewportSize({ width: 390, height: 700 });
      const end = its(page).getByText(/^Brigade looks for a password/);
      await end.scrollIntoViewIfNeeded();
      const isInSight = (what: Locator) => what.evaluate((one) => new Promise<boolean>((said) => new IntersectionObserver(([it]) => said(it!.intersectionRatio > 0.99)).observe(one)));
      assert.equal(await isInSight(its(page).getByRole("heading", { level: 2 })), false, "it is scrolled");
      await comes(page);
      await alert.waitFor();
      await until(() => isInSight(alert), "what came of the press is in sight");
      assert.equal(await alert.locator("b").innerText(), "The lists on the board here have changed since you looked, so nothing has come yet.");
      await page.setViewportSize({ width: 1280, height: 720 });
      await alert.getByText("The lists on the board here have changed since you looked, so nothing has come yet. This is how Ferry app would come now. Look at it once more, and then bring it.", { exact: true }).waitFor();
      // Where each list goes is said as the server said it, and nothing else that was chosen is lost.
      assert.ok(Object.keys(result.beside.shown?.goes ?? {}).length > 3);
      assert.deepEqual(switches.shown, result.beside.shown);
      await until(async () => (await its(page).getByRole("button", { name: "Bring it here" }).getAttribute("aria-disabled")) === "false", "it can be brought");
      assert.equal(await its(page).getByText("Mira comes along").count(), 0);
      assert.equal([...on.board().held.values()].filter(({ whole }) => whole.elsewhere).length, 0);
      await comes(page);
      await page.waitForURL(/\/board$/);
    } finally {
      await on.end();
    }
  });

  test("a refusal stays on the page with its reason", async () => {
    const { on, page } = await start();
    try {
      on.server.switches.trello = { boards: [] };
      await comes(page);
      await its(page).getByText("This team follows Strait Ferries already, and it can follow one workspace. Let go of its boards first. Nothing was changed.").waitFor();
      assert.equal(await page.getByText("on its way").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("whoever has the board open sees that one comes, and lets go of nothing that is not theirs to", async () => {
    const { on, page } = await start();
    try {
      // The server is stopped in the middle, for as long as somebody looks.
      const { brings } = on.server.switches;
      Object.assign(brings, { cards: 4, every: 50, stopsAt: 8 });
      const other = await on.another();
      await on.open("board", TEAMS.ours, other);
      await comes(page);
      await other.locator(".state-bar").getByText("8 of 22 cards are here.").waitFor();
      on.server.switches.owns = false;
      await other.reload();
      await side(other).click();
      await other.getByRole("heading", { name: "Ferry app is on its way" }).waitFor();
      await other.getByText(/^8 of 22 cards are here\. It goes on by itself, also when you close this page\.$/).waitFor();
      // The page says it itself, and nobody is told twice.
      assert.equal(await other.locator(".state-bar").count(), 0);
      assert.equal(await other.getByRole("button", { name: "Let go of it…" }).count(), 0);
      brings.stopsAt = undefined;
      await other.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      // It was brought in another tab.
      assert.equal(await other.locator(".told").getByText("Ferry app is here").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("one that the server cannot go on with says why, and what its owner can do", async () => {
    const { on, page } = await start();
    try {
      const { brings } = on.server.switches;
      Object.assign(brings, { cards: 4, every: 30, stopsAt: 8 });
      const other = await on.another();
      await on.open("board", TEAMS.ours, other);
      await comes(page);
      await page.locator(".state-bar").getByText("8 of 22 cards are here.").waitFor();
      brings.held = "gone";
      const bar = page.locator(".state-bar", { hasText: "Ferry app" });
      await bar.getByText("Ferry app stopped on its way from Trello.").waitFor();
      assert.doesNotMatch(await bar.innerText(), /cards are here/);
      await bar.getByRole("button", { name: "See what to do" }).click();
      await page.getByRole("heading", { name: "Ferry app stopped on its way" }).waitFor();
      await page.getByText("Brigade is not on that board on Trello any more. Add it there again, then let go of it here and bring it again: the rest comes then.").waitFor();
      assert.equal(await page.getByText("It goes on by itself").count(), 0);
      await page.getByRole("heading", { name: "Changes made here stay here" }).waitFor();
      assert.equal(await page.getByRole("button", { name: "Let go of it…" }).count(), 1);
      await page.locator(".is-stopped").getByRole("button", { name: "Let go of it…" }).waitFor();
      // For somebody else there is nothing to do, so that no bar stands over their board for good. The side bar says that it is not all here.
      on.server.switches.owns = false;
      await other.reload();
      await side(other).getByText(", stopped on its way").waitFor();
      assert.equal(await other.locator(".state-bar", { hasText: "Ferry app" }).count(), 0);
      await side(other).click();
      await other.getByText("Brigade is not on that board on Trello any more. An owner of your team can see to it.").waitFor();
      assert.equal(await other.getByRole("button", { name: "Let go of it…" }).count(), 0);
      // What only whoever runs the server can mend is nobody's of the team.
      brings.held = "no_account";
      await other.reload();
      await other.getByText("This server has no account at Trello any more. Whoever runs the server can say why.").waitFor();
      assert.equal(await other.getByText("An owner of your team").count(), 0);
      // One that goes on by itself says so to everybody.
      brings.held = "down";
      await other.reload();
      await other.getByRole("heading", { name: "Ferry app is on its way" }).waitFor();
      await other.getByText("Trello does not answer at the moment. It is tried again by itself.").waitFor();
      Object.assign(brings, { held: undefined, stopsAt: undefined });
      await until(async () => [...on.board().held.values()].filter(({ whole }) => whole.elsewhere).length === 22, "it came");
      await other.reload();
      await other.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
    } finally {
      await on.end();
    }
  });

  test("of a board with no card here yet, nothing is said of its cards", async () => {
    const { on, page } = await start();
    try {
      on.server.switches.brings.held = "lists_changed";
      await comes(page);
      await page.waitForURL(/\/board$/);
      await on.open("trello");
      await page.getByText("The lists on the board here changed before the first card came.").waitFor();
      await page.getByText("0 of 22 cards are here.").waitFor();
      await page.getByText(/^You brought it here on/).waitFor();
      assert.equal(await page.getByRole("heading", { name: /^Changes / }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("a press whose answer is lost says that nobody knows, and the page finds out", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.brings.cards = 22;
      await page.route("**/bring", async (route) => (await route.fetch(), route.abort()), { times: 1 });
      // What is here is not to be heard of before the sentence is read.
      switches.failing.set("followed", { code: "unavailable", message: "The server is busy.", retryable: true, retry_after_ms: 1000 });
      await comes(page);
      const said = its(page).getByRole("alert");
      await said.getByText("No answer came, so this page cannot tell whether Ferry app is on its way. It goes on asking.").waitFor();
      assert.doesNotMatch(await said.innerText(), /Nothing was changed/);
      switches.failing.clear();
      await page.waitForURL(/\/trello$/);
      await page.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      await page.locator(".told").getByText("Ferry app is here, with 22 cards.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("whoever owns the team no more is told so once, wherever they press", async () => {
    const { on, page } = await start();
    try {
      const { server } = on;
      const told = page.locator(".told").getByText("Only an owner of the team can do that.");
      server.switches.owns = false;
      const before = server.asked.get("look")!;
      await choose(page, "Who Dana Whitfield is", "Not in the team");
      await told.waitFor();
      await page.waitForURL(/\/trello$/);
      await page.getByText("An owner of your team can bring one.").waitFor();
      assert.equal(server.asked.get("look"), before + 1);

      server.switches.owns = true;
      await on.open(`trello?board=${THERE.id}`);
      await its(page).getByRole("heading", { level: 2 }).waitFor();
      server.switches.owns = false;
      await comes(page);
      await told.waitFor();
      await page.getByText("An owner of your team can bring one.").waitFor();
      assert.equal(server.asked.get("bring"), 1);

      server.switches.owns = true;
      server.switches.brings.cards = 22;
      await on.open(`trello?board=${THERE.id}`);
      await comes(page);
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      await side(page).click();
      await page.getByRole("button", { name: "Let go of it…" }).click();
      await dialog(page).waitFor();
      server.switches.owns = false;
      await dialog(page).getByRole("button", { name: "Let go of it" }).click();
      await told.waitFor();
      await page.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      assert.equal(await page.getByRole("button", { name: "Let go of it…" }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("one that was let go of can be brought again, and what is here of it is said", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.brings.cards = 22;
      await comes(page);
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      // The way in has no more to offer than that it is here.
      await bring(page);
      await dialog(page).getByText(/^Nothing new yet/).waitFor();
      assert.equal(await dialog(page).getByRole("button", { name: /^See how it looks here/ }).count(), 0);
      await dialog(page).getByRole("button", { name: "Close" }).click();
      await side(page).click();
      switches.brings.leaves = 1500;
      await page.getByRole("button", { name: "Let go of it…" }).click();
      await dialog(page).getByRole("button", { name: "Let go of it" }).click();
      await page.getByRole("heading", { name: "Ferry app is being let go of" }).waitFor();
      assert.equal(await page.evaluate(() => document.activeElement?.tagName), "H1", "the focus is on the page, and not lost with the button");
      await page.getByText("No board from Trello comes here.").waitFor();
      const [gone] = [...on.board().held.values()].filter(({ whole }) => whole.elsewhere);
      await on.open(`trello?board=${THERE.id}`);
      await page.getByText("22 cards. All of them are here already.").waitFor();
      await its(page).getByText("All 22 of its cards are here already, and stay as they are.").waitFor();
      // Somebody who came along the first time, and is somebody of the team now: two persons are one then, as on People.
      const forGood = its(page).getByText("With “Bring it here”, everything Jonas Beck did and is assigned to goes to pat. This cannot be undone.");
      assert.equal(await its(page).getByText("This cannot be undone.").count(), 0);
      const later = its(page).getByText("You can change this later on the page Trello.");
      await later.waitFor();
      await choose(page, "Who Jonas Beck is", "pat");
      await forGood.waitFor();
      assert.equal(await later.count(), 0, "what cannot be undone is not to be changed later");
      await choose(page, "Who Jonas Beck is", "Not in the team");
      await forGood.waitFor({ state: "detached" });
      await later.waitFor();
      on.board().held.delete(gone!.whole.id);
      await page.reload();
      await page.getByText("22 cards. 21 of them are here already.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("the question about letting go goes with a board that was let go of in another tab, and does not come back by itself", async () => {
    const { on, page } = await start();
    try {
      on.server.switches.brings.cards = 22;
      await comes(page);
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      await side(page).click();
      await page.getByRole("button", { name: "Let go of it…" }).click();
      await dialog(page).waitFor();
      const other = await on.another();
      await on.open("trello", TEAMS.ours, other);
      await other.getByRole("button", { name: "Let go of it…" }).click();
      await dialog(other).getByRole("button", { name: "Let go of it" }).click();
      await other.getByText("No board from Trello comes here.").waitFor();
      // Whoever comes back to a tab has what is so now.
      const comesBack = () => page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange")));
      await comesBack();
      await page.getByText("No board from Trello comes here.").waitFor();
      assert.equal(await dialog(page).count(), 0);
      assert.equal(await page.evaluate(() => document.activeElement?.tagName), "H1");
      await on.open(`trello?board=${THERE.id}`, TEAMS.ours, other);
      await comes(other);
      await other.waitForURL(/\/board$/);
      await comesBack();
      await page.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      assert.equal(await dialog(page).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("what is here from Trello is asked for less and less while nothing comes, and by no page that nobody sees", async () => {
    const { on, page } = await start();
    try {
      const { server } = on;
      Object.assign(server.switches.brings, { cards: 0, every: 20 });
      await comes(page);
      await page.waitForURL(/\/board$/);
      await stopsTheClock(page);
      await page.reload();
      await page.locator(".state-bar").getByText("Ferry app is on its way from Trello.").waitFor();
      const asked = () => server.asked.get("followed")!;
      const runs = async (seconds: number) => {
        for (let second = 0; second < seconds; second++) await page.clock.runFor(1000);
      };
      const before = asked();
      await runs(60);
      const first = asked() - before;
      assert.ok(first >= 3 && first <= 10, `${first} in the first minute`);
      const hides = (is: boolean) => page.evaluate((is) => {
        Object.defineProperty(document, "hidden", { configurable: true, get: () => is });
        document.dispatchEvent(new Event("visibilitychange"));
      }, is);
      await hides(true);
      const unseen = asked();
      await runs(60);
      assert.equal(asked(), unseen);
      server.switches.brings.cards = 22;
      await until(async () => [...on.board().held.values()].filter(({ whole }) => whole.elsewhere).length === 22, "it came");
      await hides(false);
      await page.locator(".state-bar", { hasText: "Ferry app" }).waitFor({ state: "detached" });
      assert.equal(asked(), unseen + 1, "whoever comes back sees it at once");
    } finally {
      await on.end();
    }
  });

  test("a page that hears nothing of what is here says so, and goes on asking", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.failing.set("followed", { code: "unavailable", message: "The server is busy.", retryable: true });
      await on.open("trello");
      await page.getByText("The server is busy. This page goes on asking.").waitFor();
      switches.failing.clear();
      await page.getByText("No board from Trello comes here.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("where a list goes and who somebody is are chosen, and the board is drawn with it", async () => {
    const { on, page } = await start("work");
    try {
      await head(page, "ideas").waitFor();
      await choose(page, "Where Ideas goes", "Todo");
      await until(async () => (await head(page, "todo").textContent()) === "Todo 12", "the cards of both in one list");
      assert.equal(await head(page, "ideas").count(), 0);
      await its(page).getByText("Jonas and Mira come along").waitFor();
      await choose(page, "Who Jonas Beck is", "pat");
      await its(page).getByText("Mira comes along").waitFor();
      // The first choice is still there.
      assert.equal(await head(page, "todo").textContent(), "Todo 12");
      await choose(page, "Who Jonas Beck is", "Not in the team");
      await its(page).getByText("Jonas and Mira come along").waitFor();

      // One that is refused changes nothing, and is said.
      on.server.switches.failing.set("look", { code: "unavailable", message: "The server is busy.", retryable: true });
      await choose(page, "Where Next up goes", "Doing");
      await its(page).getByRole("alert").getByText("The server is busy. Nothing was changed.").waitFor();
      assert.equal(await head(page, "todo").textContent(), "Todo 12");
      on.server.switches.failing.clear();
      await choose(page, "Where Next up goes", "Doing");
      await until(async () => (await head(page, "doing").textContent()) === "Doing 9", "the choice made again");
      assert.equal(await its(page).getByRole("alert").count(), 0);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "a public board with thirty lists says who can read it, and lets the lists that are one be others", async () => {
    const { on, page } = await start("public");
    try {
      await its(page).getByText("Ferry app is public on Trello.").waitFor();
      await its(page).getByRole("heading", { name: "30 lists there, 24 here" }).waitFor();
      assert.equal(await page.locator(".column").count(), 24);
      assert.equal(await its(page).getByRole("heading", { name: "Where each list goes" }).count(), 0);
      await its(page).getByRole("button", { name: "Choose others" }).focus();
      await page.keyboard.press("Enter");
      await its(page).getByRole("heading", { name: "Where each list goes" }).waitFor();
      assert.equal(await page.evaluate(() => document.activeElement!.textContent), "Where each list goes");
      assert.equal(await its(page).getByRole("button", { name: /^Where .* goes: / }).count(), 30);
      // A name over two lines has every head as high as its own, and is whole for whoever rests there.
      const heads = await page.locator(".column > header").evaluateAll((all) => all.map((head) => Math.round(head.getBoundingClientRect().height)));
      assert.equal(new Set(heads).size, 1);
      assert.ok(await page.locator(".lists[data-long]").count());
      assert.equal(await page.getByTitle("Old ideas from the harbour office").first().count(), 1);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "on a phone all of it is one page, whose last line is above the two buttons at its end", async () => {
    const { on, page } = await start("public");
    try {
      await page.setViewportSize({ width: 390, height: 844 });
      await until(() => page.locator(".stage").evaluate((stage) => (stage.scrollTo(0, 1e6), stage.scrollTop > 0)), "a page that scrolls");
      const [last, buttons] = [await its(page).locator(".body p").last().boundingBox(), await its(page).locator("footer").boundingBox()];
      assert.ok(last!.y > 0 && last!.y + last!.height <= buttons!.y && buttons!.y + buttons!.height <= 844, JSON.stringify([last, buttons]));
      assert.ok(await its(page).evaluate((look) => [look, ...look.querySelectorAll("*")].every((one) => !["auto", "scroll"].includes(getComputedStyle(one).overflowY) || one.scrollHeight <= one.clientHeight)), "nothing in it scrolls by itself");
    } finally {
      await on.end();
    }
  });

  test("a tag can have a name that every object has, on the board too", async () => {
    const on = await Session.start({ browser });
    try {
      for (const { whole } of on.board().held.values()) whole.tags.push("constructor");
      const page = await on.open("board");
      await page.locator(".board .tag", { hasText: "constructor" }).first().waitFor();
    } finally {
      await on.end();
    }
  });

  test("a choice whose answer comes after a later one was refused is kept, and the next goes on from it", async () => {
    const { on, page } = await start("work");
    try {
      const held: (() => void)[] = [];
      const asked: unknown[] = [];
      await page.route("**/look", async (route) => {
        const { answers } = route.request().postDataJSON() as { answers: object };
        const nth = asked.push(answers);
        if (nth === 1) await new Promise<void>((go) => held.push(go));
        if (nth === 2) return route.fulfill({ status: 503, contentType: "application/json", body: JSON.stringify({ ok: false, protocol_version: "1", error: { code: "unavailable", message: "The server is busy.", retryable: true } }) });
        return route.continue();
      });
      await choose(page, "Where Ideas goes", "Todo");
      await choose(page, "Who Jonas Beck is", "pat");
      await its(page).getByRole("alert").getByText("The server is busy. Nothing was changed.").waitFor();
      held[0]!();
      await until(async () => (await head(page, "todo").textContent()) === "Todo 12", "the first choice");
      assert.equal(await its(page).locator(".body").getAttribute("aria-busy"), "false");
      await its(page).getByRole("alert").waitFor();
      await choose(page, "Who Mira Lund is", "pat");
      await until(async () => (await its(page).getByRole("alert").count()) === 0, "the next answer");
      assert.deepEqual(Object.keys(asked.at(-1) as object), ["lists", "people"]);
      assert.equal(await head(page, "todo").textContent(), "Todo 12");
      // Whoever comes back finds it as it was.
      await its(page).getByRole("button", { name: "Not now" }).click();
      await page.waitForURL(/\/board$/);
      await page.goBack();
      await until(async () => (await head(page, "todo").textContent()) === "Todo 12", "as it was left");
    } finally {
      await on.end();
    }
  });

  test("a board that does not come is not drawn, and is said with its reason", async () => {
    const { on, page } = await start();
    try {
      await page.route("**/look", async (route) => {
        const answer = await (await route.fetch()).json();
        const { board, beside } = answer.result;
        Object.assign(beside.boards[0], { comes: false });
        Object.assign(beside, { lists: [], people: [], left: [{ why: "closed_board", board: "Ferry app", count: 22 }] });
        board.items = [];
        return route.fulfill({ json: answer });
      });
      await page.setViewportSize({ width: 390, height: 844 });
      await page.reload();
      await page.getByText("This board cannot come here.").waitFor();
      await page.getByText("Ferry app is closed on Trello.").waitFor();
      assert.equal(await page.getByText("It does not come.").count(), 0, "the title has said so");
      assert.equal(await page.getByRole("button", { name: "Bring it here" }).count(), 0);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "in every width the board and what is said of it are both there, whatever they are called", async () => {
    const { on, page } = await start();
    try {
      const name = "Ferry".repeat(22);
      await page.route("**/look", async (route) => {
        const text = await (await route.fetch()).text();
        return route.fulfill({ contentType: "application/json", body: text.replaceAll("Ferry app", name) });
      });
      await page.reload();
      await its(page).getByRole("heading", { level: 2 }).waitFor();
      for (const width of [1440, 1280, 1024, 988, 800, 761, 760, 390, 320]) {
        await page.setViewportSize({ width, height: 800 });
        await page.locator(".board[data-look] .card").first().waitFor();
        const fits = await its(page).evaluate((look) => [look.getBoundingClientRect().right, ...[...look.querySelectorAll(".body *")].map((one) => one.getBoundingClientRect().right)].every((right) => right <= innerWidth + 0.5));
        assert.ok(fits, `at ${width}`);
      }
      // What stands there without a board is seen in each of them too.
      await page.route("**/look", (route) => route.fulfill({ status: 503, contentType: "application/json", body: JSON.stringify({ ok: false, protocol_version: "1", error: { code: "unavailable", message: "The server is busy.", retryable: true } }) }));
      await page.reload();
      for (const width of [1280, 800, 390]) {
        await page.setViewportSize({ width, height: 800 });
        await page.getByRole("button", { name: "Ask again" }).waitFor();
      }
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "what is told lies over nothing of what stands beside it", async () => {
    const { on, page } = await start();
    try {
      await page.locator(".side").getByRole("link", { name: "Board", exact: true }).click();
      await page.locator(".board .card").first().hover();
      await page.keyboard.press("x");
      await dialog(page).getByRole("combobox").fill("Done");
      await page.keyboard.press("Enter");
      const told = page.locator(".told [role=status] > div");
      await told.waitFor();
      await told.hover();
      await bring(page);
      await dialog(page).getByRole("button", { name: /^See how it looks here/ }).click();
      await its(page).getByRole("button", { name: "Not now" }).waitFor();
      for (const width of [1280, 390, 320]) {
        await page.setViewportSize({ width, height: 720 });
        const [one, beside, all] = [(await told.boundingBox())!, (await its(page).boundingBox())!, (await page.locator("main").boundingBox())!];
        assert.ok(one.x + one.width <= beside.x || one.y >= all.y + all.height, `at ${width}: ${JSON.stringify([one, beside])}`);
      }
    } finally {
      await on.end();
    }
  });

  test("an owner whose board is empty finds the one at Trello by itself, and sees it as it would look here", async () => {
    const on = await owned();
    const { switches } = on.server;
    try {
      on.board().held.clear();
      switches.trello = { boards: [] };
      const page = await on.open("home");
      await page.getByText("Is the work on Trello already?").waitFor();
      await page.getByRole("button", { name: "Bring it from Trello" }).click();
      await dialog(page).getByText("brigade@ferry.example").waitFor();
      await dialog(page).getByText(/^Nothing new yet, seen [4-9] seconds ago\./).waitFor();
      switches.trello = { boards: [{ ...THERE, at: new Date(Date.now() - 6000).toISOString() }] };
      await dialog(page).getByText(/Kim Ortiz added Brigade on Trello, \d+ seconds ago\. No card on it has been read yet\./).waitFor();
      await dialog(page).getByText("Ferry app, workspace Strait Ferries").waitFor();
      assert.equal(await dialog(page).getByText("Nothing new yet").count(), 0);
      assert.equal(on.server.asked.get("look") ?? 0, 0);
      switches.reading = 2;
      await dialog(page).getByRole("button", { name: "See how it looks here: Ferry app" }).click();
      await its(page).getByRole("heading", { name: "Bring Ferry app here?" }).waitFor();
      assert.equal(on.server.asked.get("look"), 3, "asked again while it was read");
    } finally {
      await on.end();
    }
  });

  test("where several teams have it a name shows whose the board is, and what goes wrong is said", async () => {
    const on = await owned();
    const { switches } = on.server;
    try {
      switches.trello = { is_alone: false, boards: [], word: "ferry-7Q2K" };
      const page = await on.open("lists");
      await page.getByRole("button", { name: "Bring it from Trello" }).click();
      await dialog(page).getByText("ferry-7Q2K").waitFor();
      await dialog(page).getByText(/^No such list yet/).waitFor();
      // The name ended, after its hour or with a restart, and whoever used it is told how to go on.
      const changed = dialog(page).locator(".its-change");
      assert.equal(await changed.count(), 0);
      const copies = dialog(page).locator("li", { hasText: "Make a list" }).getByRole("button");
      await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { value: { writeText: async () => undefined } }));
      for (const word of ["ferry-3D4W", "ferry-9R2C"]) {
        await copies.click();
        await copies.getByText("Copied").waitFor();
        switches.trello.word = word;
        await dialog(page).locator("code", { hasText: word }).waitFor();
        assert.equal(await copies.innerText(), "Copy");
        await dialog(page).locator(".its-change", { hasText: "If you made a list with the name from before, rename it to this one." }).waitFor();
        await dialog(page).getByRole("status").filter({ hasText: `The name has changed. It is ${word} now.` }).waitFor({ state: "attached" });
      }
      switches.trello.is_strangers = true;
      await dialog(page).getByText("we cannot tell that an admin of its board made it").waitFor();
      switches.trello = { is_alone: false };
      await dialog(page).getByRole("button", { name: "It is another board" }).click();
      await dialog(page).getByText("ferry-4M7X").waitFor();
      assert.equal(await changed.count(), 0);
      // The server is told which one the page has, and gives another where that one ended. After a restart it has forgotten both.
      await until(() => switches.had === "ferry-4M7X", "the page says which name it has");
      await dialog(page).getByText("ferry-4M7X").waitFor({ state: "detached" });
      assert.equal(await changed.count(), 0);
      switches.trello = { is_alone: false, boards: [], word: "ferry-5T8N" };
      await dialog(page).locator("code", { hasText: "ferry-5T8N" }).waitFor();
      await changed.waitFor();
      switches.trello = { boards: [], trouble: "refused" };
      await dialog(page).getByText("Trello does not let Brigade in at the moment.").waitFor();
      switches.failing.set("from-trello", { code: "unavailable", message: "The server is busy.", retryable: true });
      await dialog(page).getByText("The server is busy.").waitFor();
      switches.failing.clear();
      switches.trello = { boards: [THERE, { id: "0", name: "Quays and signs" }] };
      // Each that comes by itself has a button of its own.
      await until(async () => (await dialog(page).getByRole("button", { name: /^See how it looks here/ }).count()) === 2, "both can be looked at");
      await dialog(page).getByText("We cannot tell by whom.").waitFor();
      // One that was taken away meanwhile.
      await dialog(page).getByRole("button", { name: "See how it looks here: Quays and signs" }).click();
      await page.getByText("Brigade does not see that board any more.").waitFor();
      assert.equal(await page.getByRole("button", { name: "Ask again" }).count(), 0);
      assert.ok(!(await page.getByRole("button", { name: "New work item" }).isVisible()));
      await page.getByRole("button", { name: "Look for it" }).click();
      await dialog(page).getByRole("button", { name: "See how it looks here: Ferry app" }).click();
      await its(page).getByRole("heading", { level: 2 }).waitFor();
      // The server was started again since: it reads the board once more, and what was chosen is kept.
      await choose(page, "Who Jonas Beck is", "pat");
      await its(page).getByText("Mira comes along").waitFor();
      switches.forgets = true;
      await choose(page, "Who Mira Lund is", "pat");
      await its(page).getByText("Mira comes along").waitFor({ state: "detached" });
      assert.equal(switches.forgets, false);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "the way in fits every width, whatever is in it", async () => {
    const on = await owned();
    try {
      on.board().held.clear();
      const long = "Ferry".repeat(22);
      on.server.switches.trello = { is_alone: false, word: "ferry-7Q2K", mail_address: `${long}@ferry.example`, boards: [{ ...THERE, name: long, workspace: long, by: long }, THERE] };
      const page = await on.open("home");
      for (const width of [1280, 390, 320]) {
        await page.setViewportSize({ width, height: 800 });
        await page.getByRole("button", { name: "Bring it from Trello" }).click();
        await dialog(page).getByRole("button", { name: "See how it looks here: Ferry app" }).waitFor();
        const right = await dialog(page).evaluate((all) => Math.max(...[...all.querySelectorAll("*:not(.said, .said *)")].map((one) => one.getBoundingClientRect().right)) - all.getBoundingClientRect().right);
        assert.ok(right <= 0.5, `at ${width}: ${right}`);
        await dialog(page).getByRole("button", { name: "Close" }).click();
      }
    } finally {
      await on.end();
    }
  });

  test("it is the owner's where it is on, and goes when it is turned off", async () => {
    const on = await Session.start({ browser });
    try {
      const at = `trello?board=${THERE.id}`;
      const page = await on.open(at);
      await page.waitForURL(/\/board$/);
      const of = `${TEAMS.ours} trello`;
      Object.assign(on.server.switches, { look: "empty" });
      on.server.switches.trials.set(of, "everybody");
      await on.open(at);
      await page.waitForURL(/\/trello$/);
      await page.getByText("An owner of your team can bring one.").waitFor();
      await on.open("lists");
      await page.getByRole("button", { name: "Add", exact: true }).waitFor();
      assert.equal(await page.getByText("Is some of the work on Trello?").count(), 0, "whoever is not the owner");
      assert.equal(on.server.asked.get("look") ?? 0, 0);
      on.server.switches.owns = true;
      await on.open(at);
      await its(page).getByRole("heading", { level: 2 }).waitFor();
      on.server.switches.trials.delete(of);
      await choose(page, "Who Jonas Beck is", "pat");
      await page.getByText("This page is no longer on for you.").waitFor();
      // Who owns the team is told what they can do, and is taken there.
      await page.getByText("It is in trial, and you can turn it on again. Nothing is gone from the board. While it is off, nothing comes from Trello.").waitFor();
      assert.deepEqual(await page.locator(".empty button").allInnerTexts(), ["To its switch", "To Home"]);
      await page.getByRole("button", { name: "To its switch" }).click();
      await page.waitForURL(/\/people#in-trial$/);
      const title = page.getByRole("heading", { name: "In trial" });
      await title.waitFor();
      await until(() => title.evaluate((one) => one === document.activeElement), "the focus on the switches");
      await on.open("lists");
      await page.getByRole("button", { name: "Add", exact: true }).waitFor();
      assert.equal(await page.getByText("Is some of the work on Trello?").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("whoever only looks is told too that it was turned off", async () => {
    const on = await owned();
    try {
      const page = await on.open("lists");
      await stopsTheClock(page);
      await page.getByRole("button", { name: "Bring it from Trello" }).click();
      await dialog(page).getByRole("button", { name: /^See how it looks here/ }).click();
      await its(page).getByRole("heading", { level: 2 }).waitFor();
      await page.clock.runFor(61_000);
      assert.equal(await page.getByText("This page is no longer on for you.").count(), 0);
      on.server.switches.trials.delete(`${TEAMS.ours} trello`);
      await page.clock.runFor(60_000);
      await page.getByText("This page is no longer on for you.").waitFor();
    } finally {
      await on.end();
    }
  });
});
