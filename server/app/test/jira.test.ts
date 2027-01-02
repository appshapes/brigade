// The page Jira (work item 834): what a space is called that is here, and how it stands, is paused and is let go of.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import { archivedAsked, archivedSaid, ofArchived } from "../src/core/archived.ts";
import { arrived, happened, howFar, stopsBy, toolOf } from "../src/core/followed.ts";
import { goingOf } from "../src/core/files-go.ts";
import { becomes, readBy, takesNew } from "../src/core/goes-there.ts";
import { allStays, apartName, apartSaid, askedSaid, barSaid, cameSaid, goesSaid, isCut, numbersSaid, standsOf, stayed, staysSaid, unreadSaid, waitSaid } from "../src/core/in-step.ts";
import { differences, tellsOf } from "../src/core/look.ts";
import { goesTo, lacksSaid, needsSaid } from "../src/core/to-jira.ts";
import type { ApartFrom, BoardFollowed, EndsThere, FilesCome, LeftThere } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const NOW = "2027-01-01T12:00:00Z";
const space = (is: Partial<BoardFollowed> = {}): BoardFollowed => ({ tool: "jira", id: "10041", name: "Ferry app", link: "", by: "", since: NOW, is: "here", cards: 22, space: { key: "FERRY-41", for_some: 0, hidden: 0 }, ...is });
const ENDS: EndsThere[] = [{ id: "4", name: "Done", is_dropped: false }, { id: "5", name: "Released", is_dropped: false }, { id: "6", name: "Rejected", is_dropped: true, lacks: ["Bug"] }, { id: "7", name: "Won’t do", is_dropped: true }];
/** Every reason for which something that was changed here stays here, with the designer's words for it. */
const STAYS: [Parameters<typeof staysSaid>[0], string][] = [
  [{ why: "no_way", field: "list", from: "In progress", to: "Done" }, "It is still in “In progress” there, and Jira has no step from there to “Done”. Somebody can move it on step by step in Jira, or back here."],
  [{ why: "asks_first", field: "list", from: "To do", to: "Done", asks: ["Fix version", "Due date"] }, "It stays in “To do” there until “Fix version” and “Due date” are filled in. After that it goes by itself."],
  [{ why: "asks_first", field: "list", from: "To do", to: "Done", asks: ["Due date"] }, "It stays in “To do” there until “Due date” is filled in. After that it goes by itself."],
  [{ why: "asks_during", field: "state", from: "In progress", to: "Done", asks: ["Resolution"] }, "It is still in “In progress” there. The step to “Done” asks for “Resolution”, which a person has to choose. Somebody can take that step in Jira."],
  [{ why: "refused", field: "list", from: "To do", to: "Waiting for review", says: "Somebody has to have it first" }, "It is still in “To do” there. Jira did not take the step to “Waiting for review”, and says: “Somebody has to have it first”. It is tried again within the hour, and sooner when somebody changes it there."],
  [{ why: "refused", field: "list", from: "To do", to: "Done" }, "It is still in “To do” there. Jira did not take the step to “Done”. It is tried again within the hour, and sooner when somebody changes it there."],
  [{ why: "refused" }, "Jira did not take a comment on it. It is tried again within the hour, and sooner when somebody changes it there."],
  [{ why: "not_named", field: "state", from: "Someday" }, "It is still in “Someday” there, because no status is chosen for dropped work."],
  [{ why: "done_again", field: "state", from: "In progress" }, "It is still in “In progress” there, because the status for done work has to be chosen again. An owner of the team can do that on the page Jira. After that it goes by itself."],
  [{ why: "dropped_again", field: "state", from: "In progress" }, "It is still in “In progress” there, because the status for dropped work has to be chosen again. An owner of the team can do that on the page Jira. After that it goes by itself."],
  [{ why: "kind_lacks_it", field: "state", from: "Someday", to: "Rejected", kind: "Bug" }, "It is still in “Someday” there, because a Bug has no “Rejected” in Jira."],
  [{ why: "kind_lacks_it", field: "state", from: "Someday", to: "Rejected", kind: "Epic" }, "It is still in “Someday” there, because an Epic has no “Rejected” in Jira."],
  [{ why: "no_list", field: "list" }, "No status in Ferry app goes with “Doing”."],
  [{ why: "too_long" }, "A comment on it is too long for Jira."],
  [{ why: "too_long", field: "text" }, "Its description is too long for Jira."],
  [{ why: "password" }, "A comment on it has what looks like a password, which stays here."],
  [{ why: "password", field: "title" }, "Its title has what looks like a password, which stays here."],
  [{ why: "not_whole", field: "text" }, "Its description is not whole here, so the one in Jira is left as it is."],
  [{ why: "refused", field: "text", says: "It is locked" }, "Jira did not take the change, and says: “It is locked”. It is tried again within the hour, and sooner when somebody changes it there."],
  [{ why: "refused", field: "person" }, "Jira does not let Sam Okafor have work in Ferry app."],
  [{ why: "nobody_there", field: "person" }, "We do not know who Sam Okafor is in Jira. An owner of the team can say so on the page Jira, under “Who is who”."],
  [{ why: "wants", kind: "Task", asks: ["Team"] }, "A new Task in Ferry app needs “Team” filled in, and Brigade does not know what to put there. Somebody can make it in Jira. It comes here then as a work item of its own."],
  [{ why: "refused", kind: "Task", says: "Nobody can add work now" }, "Jira did not make a new Task of it, and says: “Nobody can add work now”. It is tried again within the hour."],
  [{ why: "waits" }, "Jira has not answered yet. It is there after that, mostly within a few minutes."],
  [{ why: "unread" }, "It cannot go to Jira now: Brigade’s server cannot read its own list of the work items it asked for. Please tell whoever runs the server. The reason is in its log. Once that is put right, this goes on by itself."],
  [{ why: "unclear", on: "Quays" }, "Jira’s answer was lost, so it is not known whether this is in Quays. Look there first: if it is there, it comes here as a work item of its own. If it is not, put this one there."],
  [{ why: "not_made" }, "It is not in Ferry app yet, and Brigade does not know why. Look there first: if it is there, it comes here as a work item of its own. If it is not, put this one there."],
  [{ why: "no_card" }, "The type that was chosen for new work is not in Ferry app any more. An owner of the team can choose another one on the page Jira."],
  [{ why: "full" }, "It can take no more changes."],
  [{ why: "of tomorrow" }, "It is another in Jira."],
];
const has = (again_hours: number, who: { who: string | undefined; isYou: boolean } = { who: "Sam Okafor", isYou: false }) => ({ board: "Ferry app", list: "Doing", ...who, jira: { again_hours } });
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
    ...STAYS.map(([, says]) => says), ...[1, 12].flatMap((n) => [waitSaid(n, t), unreadSaid(n, t)]), ...(["unclear", "not_made"] as const).map((why) => askedSaid({ why }, t)),
    ...TAKING.flatMap((one) => [readBy(one, "todo"), becomes({ list: "todo", number: 10_001, comments: 2, files: 1 }, [one])]), ...(["key_only_reads", "board_only_reads"] as const).map((bar) => Object.values(standsOf(space({ writes: { by: "", since: NOW, bar } }), { now: NOW }, at))), ...ENDS.flatMap(({ id }) => lacksSaid(ENDS, { done: "4", dropped: id })),
    numbersSaid([10_001], true, t), numbersSaid([10_001], false, t), numbersSaid([10_001, 20_001], true, t),
    ...[...reasons.map((why) => left(why, { card: 41, title: "Show the departures", name: "Kim Ortiz" })), ...ofAll.map((why) => left(why, { name: "Kim Ortiz" }))].map((one) => stayed([one], undefined, space()).map(({ title, says }) => [title, says])),
    ...[...reasons, "too_many_cards", "too_many_links", "long_title", "too_many_on_card", "unread"].map((why) => differences({ tool: "Jira", boards: [], left: [left(why as LeftThere["why"], { card: 41, title: "Show the departures", name: "Kim Ortiz" })], key: "FERRY-41" }).map((one) => Object.values(one))),
  ].flat(3).filter((one) => typeof one === "string");
  assert.ok(said.length > 120, `${said.length} sentences`);
  for (const one of said) assert.doesNotMatch(one, /Trello|\bcards?\b|archive|on Jira|undefined/i);
  assert.ok(said.includes("Ferry app has more work items than there is room for here."));
  assert.ok(said.includes("on a work item that has more than 50. A work item takes up to 50, so they stay in Jira."));
});

test("why a change stays here is said in the words for Jira, with the time until it is tried again", () => {
  for (const [stay, says] of STAYS) assert.equal(staysSaid(stay, has(1)), says);
  assert.match(staysSaid({ why: "refused", field: "list", from: "To do", to: "Done" }, has(3)), / It is tried again within 3 hours, and sooner when somebody changes it there\.$/);
  const you = has(1, { who: "Sam Okafor", isYou: true });
  assert.equal(staysSaid({ why: "refused", field: "person" }, you), "Jira does not let you have work in Ferry app.");
  assert.match(staysSaid({ why: "nobody_there", field: "person" }, you), /^We do not know who you are in Jira\. /);
  // Somebody took it off them since.
  const nobody = has(1, { who: undefined, isYou: false });
  assert.equal(allStays([{ why: "nobody_there", field: "person" }], nobody), "");
  assert.match(staysSaid({ why: "refused", field: "person" }, nobody), /^Jira did not take the change\. /);
  assert.equal(waitSaid(3, tellsOf(space())), "3 work items are on their way to Jira, which has not answered yet. They are there after that, mostly within a few minutes.");
});

test("how work ends there is what was chosen, or else the first status of each kind, and what a type lacks is said", () => {
  const ends = (of: EndsThere[]) => ({ space: { key: "", for_some: 0, hidden: 0, ends: of } });
  const writes = { by: "", since: NOW, done_to: "5", dropped_to: null };
  assert.deepEqual(goesTo(ends(ENDS)), { done: "4", dropped: "6" });
  assert.deepEqual(goesTo(ends(ENDS.slice(0, 2))), { done: "4", dropped: undefined }, "nothing there ends dropped work");
  assert.deepEqual(goesTo({ ...ends(ENDS), writes }), { done: "5", dropped: undefined }, "it was chosen that it stays");
  assert.equal(goesTo(ends([])), undefined, "the space was not read yet");
  assert.equal(goesTo({}), undefined, "nothing is known of it");
  assert.deepEqual(lacksSaid(ENDS, { done: "4", dropped: "6" }), ["A Bug has no “Rejected” in Jira. One that is dropped here stays as it is there."]);
  assert.deepEqual([lacksSaid(ENDS, { done: "4", dropped: "7" }), lacksSaid(ENDS, { done: "4", dropped: undefined })], [[], []]);
  const many = [{ ...ENDS[0]!, lacks: ["Bug", "Story", "Spike", "Improvement"] }];
  assert.deepEqual(lacksSaid(many, { done: "4", dropped: undefined }), ["Bug, Story and 2 other types have no “Done” in Jira. Work of these types that is done here stays as it is there."]);
  const of = (kind: string) => lacksSaid([{ ...ENDS[0]!, lacks: [kind] }], { done: "4", dropped: undefined })[0]!.split(" has")[0];
  assert.deepEqual(["Improvement", "User story"].map(of), ["An Improvement", "A User story"]);
});

const writes = { by: "", since: NOW, new_as: { id: "10001", name: "Task" } };
/** A space that new work can go to, also right after a start, when nobody knows what its type is called. */
const TAKING = [space({ writes }), space({ writes: { ...writes, new_as: { id: "10001" } } })];
test("new work goes to a space as one type of work that Brigade may make there, and no file does", () => {
  assert.deepEqual(TAKING.map(takesNew), [true, true]);
  const { new_as: _, ...unsaid } = writes;
  assert.deepEqual([takesNew(space({ writes: unsaid })), takesNew(space({ writes: { ...writes, lacks: ["make"] } })), takesNew(space({ writes: { ...writes, lacks: ["assign"] } }))], [false, false, true]);
  assert.equal(goingOf(space({ writes, files: { is: "yes", goes: {} } as FilesCome })), undefined);
});

test("who reads what goes to a space is said before it goes, and what it becomes there", () => {
  const [one, unnamed] = TAKING as [BoardFollowed, BoardFollowed];
  const reads = "Everybody who can read Ferry app in Jira reads it too, and that can be your whole company.";
  assert.deepEqual([readBy(one, "todo"), readBy(unnamed, "todo")], [`${reads} It becomes a Task there.`, reads]);
  const of = (comments: number, files: number) => becomes({ list: "todo", number: 10_001, comments, files }, [one]);
  assert.match(becomes({ list: "todo", number: 10_001, comments: 0, files: 0 }, [one, { ...one, name: "Pier desk" }]), /^Everybody who can read a space in Jira reads what goes there, and that can be your whole company\. It gets its key from Jira then\./);
  const says = "In Ferry app, everybody who can read that space reads it too, and that can be your whole company. It becomes a Task there. It gets its key from Jira then. 10001 goes on finding it.";
  assert.deepEqual([of(0, 0), of(2, 0), of(2, 1)], [says, `${says} Its comments so far stay here.`, `${says} Its file stays here, and its comments so far.`]);
  assert.deepEqual([needsSaid([]), needsSaid(["Severity"]), needsSaid(["Severity", "Team"]), needsSaid(["Severity", "Team", "Area"])], [undefined, "needs “Severity”", "needs “Severity” and “Team”", "needs “Severity” and 2 others"]);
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
  assert.deepEqual(of(1, 3, 9), ["9 comments and up to 4 work items that only some may read. Jira shows them only to some people, so none of them comes here. It can be fewer work items: for a while, Jira also counts those that were moved to another space."]);
  // Jira counts one that it does not show, and that can be one that was moved away: where nothing but that is known, the line says it as well.
  assert.deepEqual(of(0, 2, 0), ["Up to 2 work items that only some may read. Jira shows them only to some people, so none of them comes here. It can be fewer work items: for a while, Jira also counts those that were moved to another space."]);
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
      await its.getByText("It can be fewer work items: for a while, Jira also counts those that were moved to another space.").waitFor();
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
      assert.deepEqual(await page.getByRole("button", { name: /^Bring it from/ }).allInnerTexts(), ["Bring it from Jira"], "another space of Jira can come");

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

  test("a second space comes onto the same board, and each has its own row, its own yes and its own way out", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      switches.stands = { space: { key: "FERRY-41", for_some: 0, hidden: 0, ends: ENDS } };
      await on.open("jira");

      // One that is here already is said so, and nothing is asked of Jira for it.
      switches.jira = {};
      await its.getByRole("button", { name: "Bring another space…" }).click();
      const over = page.getByRole("dialog", { name: "Bring another Jira space here" });
      await over.getByText("ferry-7Q2K", { exact: true }).waitFor();
      switches.jira = { key: "FERRY" };
      await over.getByRole("textbox").fill("ferry");
      await over.getByText("Ferry app is here already. Type the key of another space.").waitFor();
      assert.equal(await over.getByText(/^No code in /).count(), 0);
      // The code and the address stay where they stood, and only the key is another.
      await over.getByText("ferry-7Q2K", { exact: true }).waitFor();
      await over.getByText("brigade-4k2m9x7qpd@serviceaccount.example", { exact: true }).waitFor();
      switches.jira = { code: "ferry-4M7X" };
      await over.getByRole("textbox").fill("PIER");
      await over.getByText("No code in PIER yet, seen 4 seconds ago.").waitFor();
      assert.equal(await over.getByText("is here already").count(), 0);
      switches.jira = { key: "PIER", space: { id: "10042", key: "PIER", name: "Pier desk" } };
      await over.getByRole("button", { name: "See how it looks here: Pier desk" }).click();
      const look = page.locator(".look");
      await look.getByText("This space of strait-ferries.example comes onto the same board as Ferry app. It follows Jira after that: what changes there changes here. Nothing goes back to Pier desk unless you allow it later.", { exact: true }).waitFor();
      await look.getByText("None of its lists is here yet. Each comes as a new one, unless you choose one that is here.").waitFor();
      await look.getByText(/is called that here too\. Each space counts from 1, so there can be FERRY-\d+ as well, and the key says which is which\.$/).waitFor();
      await page.getByRole("button", { name: "Bring it here" }).click();
      await until(() => switches.others?.length === 1, "it came");

      switches.others![0]!.space!.ends = ENDS;
      await on.open("jira");
      await its.getByRole("heading", { name: "Both spaces are in step" }).waitFor();
      const line = (name: string) => its.getByRole("region", { name: "Spaces", exact: true }).getByRole("listitem").filter({ hasText: name });
      await line("Pier desk").getByText("4 work items", { exact: true }).waitFor();
      assert.doesNotMatch((await its.innerText()).replaceAll("Somebody on Jira", ""), /Trello|\bcards?\b|\bboards?\b|on Jira/i);

      // The yes is one space's alone.
      const part = its.getByRole("region", { name: "Changes made here" });
      await part.getByRole("button", { name: "Let them go to Jira: Pier desk" }).click();
      await page.getByRole("dialog", { name: "Let changes go to Pier desk?" }).getByRole("button", { name: "Let them go there" }).click();
      await part.getByRole("heading", { name: "Changes made here go to Pier desk" }).waitFor();
      assert.deepEqual([switches.others![0]!.writes?.done_to, switches.stands.writes], ["4", undefined]);
      await part.getByRole("listitem", { name: "Changes to Ferry app" }).getByText("Changes stay here.", { exact: true }).waitFor();
      await line("Pier desk").getByText("4 work items. Changes made here go there too.", { exact: true }).waitFor();
      await line("Ferry app").getByText("7 work items. Changes made here stay here.", { exact: true }).waitFor();

      // One that cannot be opened stands first, and the other goes on.
      const since = new Date(Date.now() - 5 * 60_000).toISOString();
      switches.others![0]!.cut = { is: "taken_off", since };
      await on.open("jira");
      await its.getByRole("heading", { name: "Pier desk is not in step" }).waitFor();
      await its.getByText(/^The other space is\./).waitFor();
      assert.match(await line("Pier desk").innerText(), /Brigade cannot open it any more since .+\. We see only that, and not why\. Its work stays here as it was then\./);
      await part.getByText("Nothing goes there while Brigade cannot open it, and what is changed here meanwhile stays here. Once it is back, an owner of the team can let changes go there again.").waitFor();
      await line("Pier desk").getByRole("button", { name: "Bring it back: Pier desk" }).click();
      await page.getByRole("dialog", { name: "Bring Pier desk back" }).getByRole("button", { name: "Close" }).click();

      // It alone is let go of.
      await line("Pier desk").getByRole("button", { name: "Let go of it: Pier desk" }).click();
      await dialog(page).getByText("Brigade reads nothing more in Pier desk. It can still open it, until somebody takes that away in Jira. The other space goes on as before.").waitFor();
      await dialog(page).getByRole("button", { name: "Let go of Pier desk" }).click();
      await its.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      await its.getByRole("button", { name: "Bring another space…" }).waitFor();
      assert.deepEqual(switches.others, []);
    } finally {
      await on.end();
    }
  });

  test("where the team has as many spaces as it can, the page and the window say so", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      switches.others = Array.from({ length: 8 }, (_, nth) => space({ id: `2${nth}`, name: `Pier ${nth}`, read: new Date().toISOString(), space: { key: `PIER${nth}-1`, for_some: 0, hidden: 0 } }));
      await on.open("jira");
      // Another owner brings the tenth while the window is open.
      await its.getByRole("button", { name: "Bring another space…" }).click();
      switches.jira = {};
      switches.others.push(space({ id: "29", name: "Pier 9" }));
      const over = page.getByRole("dialog", { name: "Bring another Jira space here" });
      await over.getByText("Your team has 10 spaces here, and there is no room for another. Let go of one on the page Jira first.").waitFor();
      assert.equal(await over.getByRole("textbox").count(), 0);
      await over.getByRole("button", { name: "Close" }).click();
      await on.open("jira");
      await its.getByRole("heading", { name: "All 10 spaces are in step" }).waitFor();
      await its.getByText("A team can have 10 spaces here at most.").waitFor();
      assert.equal(await its.getByRole("button", { name: "Bring another space…" }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("an owner lets changes go there once Brigade may make them, chooses how work ends there, and stops it", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      const part = its.getByRole("region", { name: "Changes made here" });
      const lets = part.getByRole("button", { name: "Let them go to Jira…" });
      const stays = "A work item that is moved or commented on here keeps its place in Jira.";

      // Until the server has read how work ends there, nothing can be pressed.
      switches.stands = { space: { key: "FERRY-41", for_some: 0, hidden: 0, ends: [] } };
      await on.open("jira");
      await part.getByText(stays, { exact: true }).waitFor();
      assert.equal(await part.getByRole("button").count(), 0);

      // A server with an id that only reads says whose it is to change that.
      const space = { key: "FERRY-41", for_some: 0, hidden: 0, ends: ENDS };
      switches.stands = { space, only_reads: true };
      await on.open("jira");
      await part.getByText(`${stays} This server may only read there. Before changes can go to Jira too, whoever runs it has to change that.`, { exact: true }).waitFor();
      assert.equal(await part.getByRole("button").count(), 0);

      // The account may not yet: the window says who can let it, and goes on by itself.
      switches.stands = { space };
      switches.jira!.may_write = "board_only_reads";
      await on.open("jira");
      await lets.click();
      const asks = page.getByRole("dialog", { name: "Let changes go to Ferry app?" });
      await asks.getByText("Brigade may not change work items there yet. An admin of the space can give it a role that may comment on them, move them and edit them: Space settings, then Access or People. Its address there:").waitFor();
      await asks.getByText("brigade-4k2m9x7qpd@serviceaccount.example", { exact: true }).waitFor();
      await asks.getByText("It may not yet, seen 4 seconds ago. This page goes on by itself, mostly within a minute.").waitFor();
      assert.equal(await asks.getByRole("button", { name: "Let them go there" }).count(), 0);
      delete switches.jira!.may_write;
      await asks.getByText("Jira mails whoever watches a work item, reported it or has it, at each change and each comment.").waitFor();
      assert.equal(on.server.asked.get("write-back") ?? 0, 0, "nothing was asked for");

      // Both are proposed, and another one can be chosen.
      const row = (name: string) => asks.getByRole("button", { name: `What is ${name}` });
      assert.deepEqual([await row("done here").innerText(), await row("dropped here").innerText()], ["What is done here:\ngoes to Done", "What is dropped here:\ngoes to Rejected"]);
      await asks.getByText("A Bug has no “Rejected” in Jira. One that is dropped here stays as it is there.").waitFor();
      await row("dropped here").click();
      assert.deepEqual(await page.getByRole("option").allInnerTexts(), ["Rejected\nnow", "Won’t do", "Stays as it is there"]);
      await page.getByRole("option", { name: "Stays as it is there" }).click();
      await asks.getByText("stays as it is there", { exact: true }).waitFor();
      assert.equal(await asks.getByText("A Bug has no").count(), 0);
      await asks.getByRole("button", { name: "Let them go there" }).click();
      await asks.waitFor({ state: "detached" });
      await part.getByRole("heading", { name: "Changes made here go to Ferry app" }).waitFor();
      await part.getByText(/^What is moved, written, assigned or ended here changes its work item there too, and everybody who can read that space there reads it\. You allowed it on .+\.$/).waitFor();
      assert.deepEqual([switches.stands.writes?.done_to, switches.stands.writes?.dropped_to], ["4", null]);
      await until(() => part.getByRole("button", { name: "Stop sending changes…" }).evaluate((one) => one === document.activeElement), "the focus where it was");

      // The choice can be changed there, and the yes stays the one that it was.
      const { since } = switches.stands.writes!;
      await part.getByRole("button", { name: "What is done here" }).click();
      // A second choice right after it does not take it back, also where the server's word takes a while.
      await page.route("**/followed", (route) => new Promise((over) => setTimeout(over, 300)).then(() => route.continue()).catch(() => undefined));
      await page.getByRole("option", { name: "Released" }).click();
      await part.getByRole("button", { name: "What is dropped here" }).click();
      await page.getByRole("option", { name: "Won’t do" }).click();
      await until(() => switches.stands.writes?.dropped_to === "7", "the second choice went");
      await page.unroute("**/followed");
      await part.getByText("goes to Released", { exact: true }).waitFor();
      await part.getByText("goes to Won’t do", { exact: true }).waitFor();
      assert.deepEqual([switches.stands.writes?.done_to, switches.stands.writes?.since], ["5", since]);
      // Once the server's word is here, another owner chooses again what stood there before, and the page says that.
      await until(() => part.getByRole("button", { name: "What is dropped here" }).evaluate((one) => one.getAttribute("aria-disabled") !== "true"), "the choice is open again");
      const chosen = switches.stands;
      switches.stands = { ...chosen, writes: { ...chosen.writes!, dropped_to: null } };
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
      await part.getByText("stays as it is there", { exact: true }).waitFor();
      switches.stands = chosen;

      // After a start the server does not know yet which statuses there are, and says nothing of them that is not so.
      const { ends: _, ...unread } = space;
      const before = switches.stands;
      switches.stands = { ...before, space: unread };
      await on.open("jira");
      await until(async () => (await part.getByText("goes to the status that was chosen", { exact: true }).count()) === 2, "both are said so");
      assert.equal(await part.getByRole("button", { name: "What is done here" }).count(), 0);
      switches.stands = before;

      // What does not go is on the work item and on the page, but for what somebody chose so.
      const [chosenSo, saidOfIt] = STAYS.find(([{ why }]) => why === "not_named")!;
      const [one, other] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ elsewhere }) => elsewhere?.tool === "jira");
      switches.stands = { ...switches.stands, stays: [{ number: one!.number, ...STAYS[0]![0] }, { number: other!.number, ...chosenSo }] };
      await on.open("jira");
      const list = its.getByRole("region", { name: "Does not go to Jira" });
      await list.getByText(STAYS[0]![1]).waitFor();
      assert.equal(await list.getByRole("listitem").count(), 1);
      for (const [item, says] of [[one, STAYS[0]![1]], [other, saidOfIt]] as const) {
        await on.open(`board/${item!.id}`);
        await page.locator(".beside").getByText(`Does not go to Jira: ${says}`).waitFor();
      }

      // It is lost later.
      switches.stands = { ...switches.stands, writes: { ...switches.stands.writes!, bar: "board_only_reads" } };
      await on.open("jira");
      await its.getByRole("heading", { name: "Brigade may not change Ferry app now" }).waitFor();
      await its.getByText("What changes in Jira comes here. What is changed here waits. An admin of the space can let Brigade change work items there.").waitFor();
      await part.getByRole("heading", { name: "Changes made here wait" }).waitFor();
      await part.getByText("They go to Ferry app once Brigade may change work items there again.").waitFor();

      await part.getByRole("button", { name: "Stop sending changes…" }).click();
      await dialog(page).getByText("What changes here stays here from now on. What went to Jira stays there, and what changes there goes on coming here.").waitFor();
      await dialog(page).getByText("What waits here does not go there any more.").waitFor();
      await dialog(page).getByRole("button", { name: "Stop sending them" }).click();
      await part.getByRole("heading", { name: "Changes made here stay here" }).waitFor();
      await lets.waitFor();
      assert.doesNotMatch(await its.innerText(), /Trello|\bcards?\b/);
    } finally {
      await on.end();
    }
  });

  test("a status that is gone there, or that the server forgot, is chosen again, and choosing one chooses no other", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      const part = its.getByRole("region", { name: "Changes made here" });
      const row = (name: string) => part.getByRole("button", { name: `What is ${name}` });
      const values = async () => (await part.locator(".who-is-who").first().getByRole("listitem").allInnerTexts()).map((text) => text.split("\n").at(-1));
      const has = async (done_to: string | null, dropped_to: string | null, ends = ENDS) => {
        switches.stands = { space: { key: "FERRY-41", for_some: 0, hidden: 0, ends }, writes: { by: on.board().people[0]!.id, since: "2026-12-31T12:00:00Z", again_hours: 1, done_to, dropped_to } };
        await on.open("jira");
        await part.getByText("Done here", { exact: true }).waitFor();
      };
      const pick = async (name: string, options: string[], option: string) => {
        await row(name).click();
        assert.deepEqual(await page.getByRole("option").allInnerTexts(), options, "none of them is ticked");
        await page.getByRole("option", { name: option, exact: true }).click();
      };
      for (const [done_to, dropped_to] of [[null, null], ["98", "99"]] as const) {
        await has(done_to, dropped_to);
        assert.deepEqual(await values(), ["waits for a status", "waits for a status"]);
        await part.getByText("What is done or dropped here stays as it is there until you choose a status for each again, for done work first. Then it goes there by itself.").waitFor();
        assert.equal(await row("dropped here").count(), 0, "done work comes first");
        // The one that the page would propose can be chosen too.
        await pick("done here", ["Done", "Released"], "Done");
        await part.getByText("goes to Done", { exact: true }).waitFor();
        await until(async () => (await values())[1] === "waits for a status", "dropped work still waits");
        await until(() => switches.stands.writes?.done_to === "4", "the choice went");
        assert.equal(switches.stands.writes?.dropped_to, dropped_to ?? "", "and no other");
        await part.getByText("What is dropped here stays as it is there until you choose a status for it again. Then it goes there by itself.").waitFor();
        await until(() => row("dropped here").evaluate((one) => one.getAttribute("aria-disabled") !== "true"), "it can be chosen now");
        await pick("dropped here", ["Rejected", "Won’t do", "Stays as it is there"], "Stays as it is there");
        await part.getByText("stays as it is there", { exact: true }).waitFor();
        assert.equal(await part.getByText("Then it goes there by itself.").count(), 0);
        await until(() => switches.stands.writes?.dropped_to === null, "the second choice went");
        assert.equal(switches.stands.writes?.done_to, "4");
      }
      // One whose type has it under an id of its own is no other.
      const own = ENDS.map((end) => (end.id === "4" ? { ...end, also: ["41"] } : end));
      await has("41", null, own);
      assert.deepEqual(await values(), ["goes to Done", "stays as it is there"]);
      await row("done here").click();
      assert.deepEqual(await page.getByRole("option").allInnerTexts(), ["Done\nnow", "Released"]);
      await page.keyboard.press("Escape");
      // Before the statuses are read, nobody is asked to choose one.
      await has(null, null, []);
      assert.deepEqual(await values(), ["waits for a status", "waits for a status"]);
      assert.equal(await part.getByText("Then it goes there by itself.").count(), 0);
      await has("98", null);
      assert.deepEqual(await values(), ["waits for a status", "stays as it is there"]);
      await part.getByText("What is done here stays as it is there until you choose a status for it again. Then it goes there by itself.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("an owner says what new work becomes there, has it go there and stops it, and whoever adds something says it of that", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      const space = { key: "FERRY-41", for_some: 0, hidden: 0, ends: ENDS };
      const yes = { by: on.board().people[0]!.id, since: "2026-12-31T12:00:00Z", done_to: "4", dropped_to: null, again_hours: 1 };
      const part = its.getByRole("region", { name: "Changes made here" });
      const goes = part.getByRole("switch", { name: /^New work goes there too/ });
      const becomes = part.getByRole("button", { name: "What new work becomes" });
      const isOff = () => goes.evaluate((one) => one.getAttribute("aria-disabled") === "true");

      // What Brigade may not do there is said, and who can let it.
      switches.stands = { space, writes: { ...yes, new_as: { id: "10001", name: "Task" }, lacks: ["assign", "make"] } };
      await on.open("jira");
      await part.getByText("Brigade may not assign work in Ferry app, so who has it stays here. An admin of the space can let it.").waitFor();
      await part.getByText("Brigade may not make work items in Ferry app. An admin of the space can let it.").waitFor();
      assert.deepEqual([await isOff(), await becomes.count()], [true, 0]);

      // Without a type nothing goes there. One that needs what Brigade does not have cannot be chosen.
      switches.stands = { space, writes: yes };
      await on.open("jira");
      await part.getByText("Nobody has chosen yet what it becomes there.").waitFor();
      await becomes.getByText("not chosen yet", { exact: true }).waitFor();
      assert.equal(await isOff(), true);
      await becomes.click();
      await page.getByRole("option", { name: "Task" }).waitFor();
      assert.deepEqual(await page.getByRole("option").allInnerTexts(), ["Task", "Story", "Bug\nneeds “Severity”"]);
      await page.getByRole("option", { name: "Bug" }).click({ force: true });
      assert.equal(await page.getByRole("option").count(), 3, "it stays open");
      await page.getByRole("option", { name: "Story" }).click();
      await part.getByText("a Story", { exact: true }).waitFor();
      await part.getByText("Whoever adds something can still put it there.").waitFor();
      assert.deepEqual([switches.stands.writes?.new_as?.id, switches.stands.new_work], ["10002", undefined]);

      // It asks first, and the type can be chosen there too.
      await until(async () => !(await isOff()), "it can be turned on");
      await goes.click();
      const asks = page.getByRole("dialog", { name: "Let new work go to Ferry app too?" });
      await asks.getByText("Whatever somebody in harbour or their coding session adds from now on gets a work item there, unless they keep it here. Everybody who can read Ferry app in Jira reads it, and that can be your whole company. They also read what is written on it later.").waitFor();
      await asks.getByText("Jira can mail people about it, and rules can start, as with each change. What is here already stays here, and can be put there one by one.").waitFor();
      await asks.getByRole("button", { name: "What new work becomes" }).click();
      await page.getByRole("option", { name: "Task" }).click();
      await asks.getByRole("button", { name: "Let it go there" }).click();
      await asks.waitFor({ state: "detached" });
      await part.getByText("Whoever adds something can still keep it here.").waitFor();
      await part.getByText("a Task", { exact: true }).waitFor();
      assert.equal(await goes.isChecked(), true);

      // Another type alone leaves whose word it is that new work goes there.
      const { since } = switches.stands.new_work!;
      await becomes.click();
      await page.getByRole("option", { name: "Story" }).click();
      await part.getByText("a Story", { exact: true }).waitFor();
      assert.equal(switches.stands.new_work?.since, since);

      // Nor does it turn on again what another owner stopped since this page was read.
      const { new_work, ...stopped } = switches.stands;
      switches.stands = stopped;
      await becomes.click();
      await page.getByRole("option", { name: "Task" }).click();
      await part.getByText("a Task", { exact: true }).waitFor();
      assert.equal(switches.stands.new_work, undefined);
      switches.stands = { ...switches.stands, writes: { ...yes, new_as: { id: "10002", name: "Story" } }, new_work };
      await on.open("jira");
      await part.getByText("a Story", { exact: true }).waitFor();

      // Whoever adds something reads who reads it, and what it becomes.
      await on.open("board");
      await page.keyboard.press("c");
      const chip = dialog(page).locator(".chip", { hasText: "Jira:" });
      await chip.getByText("In Ferry app too").waitFor();
      await dialog(page).getByText("Everybody who can read Ferry app in Jira reads it too, and that can be your whole company. It becomes a Story there.").waitFor();
      await dialog(page).getByRole("textbox", { name: "Title" }).fill("Paint the quay");
      await dialog(page).getByRole("button", { name: /^Add the work item/ }).click();
      await dialog(page).waitFor({ state: "detached" });
      const { whole: added } = [...on.board().held.values()].at(-1)!;
      await on.open(`board/${added.id}`);
      const fact = page.locator('.beside [data-fact="Jira"]');
      await fact.getByText("On its way to Ferry app").waitFor();
      switches.stands = { ...switches.stands, stays: [{ number: added.number, why: "wants", kind: "Story", asks: ["Team"] }] };
      await on.open("jira");
      await its.getByRole("region", { name: "Does not go to Jira" }).waitFor();
      await on.open(`board/${added.id}`);
      await fact.getByText("Not in Ferry app yet").waitFor();
      await page.locator(".beside").getByText("Does not go to Jira: A new Story in Ferry app needs “Team” filled in, and Brigade does not know what to put there.").waitFor();
      await fact.getByRole("button").click();
      const picks = page.getByRole("dialog", { name: `Where ${added.number} goes` });
      await picks.getByText(`In Ferry app, everybody who can read that space reads it too, and that can be your whole company. It becomes a Story there. It gets its key from Jira then. ${added.number} goes on finding it.`).waitFor();
      await picks.getByRole("option", { name: "Only here" }).click();
      await fact.getByText("Only here").waitFor();
      await fact.getByRole("button").click();
      await picks.getByRole("option", { name: "In Ferry app too" }).click();
      await fact.getByText("On its way to Ferry app").or(fact.getByText("Not in Ferry app yet")).waitFor();

      // Where its answer was lost somebody says what is to be done.
      const asked = new Date().toISOString();
      switches.stands = { ...switches.stands, stays: [{ number: added.number, why: "unclear", on: "Ferry app", asked_at: asked, goes_to_at: asked }] };

      
      await on.open("jira");
      await its.getByText("Jira’s answer was lost, so it is not known whether this is there. Open it to look, and to put it there.").waitFor();
      await on.open(`board/${added.id}`);
      await page.locator(".beside").getByRole("link", { name: "Look in Ferry app" }).waitFor();
      await page.locator(".beside").getByRole("button", { name: "Put it there" }).waitFor();

      // What goes there can be stopped, also where Brigade may not make anything there any more.
      switches.stands = { ...switches.stands, stays: [], writes: { ...switches.stands.writes!, lacks: ["make"] } };
      await on.open("jira");
      await goes.click();
      await until(() => switches.stands.new_work === undefined, "new work stays here");

      // At the switch of Jira stands where changes go, and how they end.
      await on.open("people");
      await page.locator('[data-trial="jira"]').getByText("Changes made here go to Ferry app. Turned off, they wait, and go there once Jira is on again. To end that, first press “Stop sending changes…” on the page Jira.").waitFor();
      await on.open("jira");

      assert.doesNotMatch(await its.innerText(), /Trello|\bcards?\b/);
    } finally {
      await on.end();
    }
  });

  test("of two spaces one alone takes new work, and each says in its own part where it goes", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      const its_space = (key: string) => ({ key, for_some: 0, hidden: 0, ends: ENDS });
      const yes = { by: on.board().people[0]!.id, since: "2026-12-31T12:00:00Z", done_to: "4", dropped_to: null, again_hours: 1, new_as: { id: "10001", name: "Task" } };
      switches.stands = { space: its_space("FERRY-41"), writes: yes, new_work: { by: yes.by, since: yes.since } };
      const second = space({ id: "10042", name: "Pier desk", space: its_space("PIER-13") });
      switches.others = [second];
      await on.open("jira");
      const part = its.getByRole("region", { name: "Changes made here" });
      await part.getByRole("button", { name: "Let them go to Jira: Pier desk" }).click();
      await page.getByText("files that are added here stay here. New work goes to Ferry app as before, unless whoever adds it puts it into Pier desk. You can stop it at any time.").waitFor();
      await page.getByRole("button", { name: "Not now" }).click();

      switches.others = [{ ...second, writes: { ...yes, lacks: ["assign"] } }];
      await on.open("jira");
      const [ferry, pier] = ["Ferry app", "Pier desk"].map((name) => part.getByRole("listitem", { name: `Changes to ${name}` })) as [Locator, Locator];
      const goes = (one: Locator) => one.getByRole("switch", { name: /^New work goes there too/ });
      await ferry.getByText("Whoever adds something can still keep it here.").waitFor();
      await pier.getByText("New work goes to Ferry app now. Turn this on, and it goes to Pier desk instead.").waitFor();
      await pier.getByText("Brigade may not assign work in Pier desk, so who has it stays here. An admin of the space can let it.").waitFor();
      assert.equal(await ferry.getByText("may not assign").count(), 0);
      assert.deepEqual([await goes(part).count(), await part.locator(".new-work").count()], [2, 2], "no row for both beside those of each");

      // Whoever says where something goes reads of both, and not of the first alone.
      const reads = "Everybody who can read a space in Jira reads what goes there, and that can be your whole company.";
      await on.open("board");
      await page.keyboard.press("c");
      const adds = page.getByRole("dialog");
      await adds.getByRole("textbox", { name: "Title" }).fill("Paint the quay");
      await adds.getByRole("button", { name: /^Jira/ }).click();
      await page.getByRole("option", { name: "In Pier desk too" }).waitFor();
      await page.getByText(reads, { exact: true }).waitFor();
      await page.keyboard.press("Escape");
      await page.keyboard.press("Escape");
      await on.open("jira");

      // The type is that space's alone.
      await pier.getByRole("button", { name: "What new work becomes" }).click();
      await page.getByRole("option", { name: "Story" }).click();
      await pier.getByText("a Story", { exact: true }).waitFor();
      await ferry.getByText("a Task", { exact: true }).waitFor();

      await until(async () => (await goes(pier).getAttribute("aria-disabled")) !== "true", "it can be turned on");
      await goes(pier).click();
      const asks = page.getByRole("dialog", { name: "Let new work go to Pier desk too?" });
      await asks.getByText("It no longer goes to Ferry app.").waitFor();
      await asks.getByRole("button", { name: "Let it go there" }).click();
      await asks.waitFor({ state: "detached" });
      await ferry.getByText("New work goes to Pier desk now. Turn this on, and it goes to Ferry app instead.").waitFor();
      assert.deepEqual([await goes(ferry).isChecked(), await goes(pier).isChecked()], [false, true]);
      assert.deepEqual([switches.stands.new_work, switches.others[0]!.writes?.new_as?.id], [undefined, "10002"]);

      // It can be stopped there, and both keep their yes.
      await goes(pier).click();
      await pier.getByText("Whoever adds something can still put it there.").waitFor();
      assert.deepEqual([switches.others[0]!.new_work, switches.others[0]!.writes?.done_to, switches.stands.writes?.done_to], [undefined, "4", "4"]);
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

  withEachLetters(test, "a status that waits for the other one stands in line with it, on a phone too", async () => {
    const { on, page, its } = await start();
    try {
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      on.server.switches.stands = { space: { key: "FERRY-41", for_some: 0, hidden: 0, ends: ENDS }, writes: { by: on.board().people[0]!.id, since: NOW, again_hours: 1, done_to: null, dropped_to: null } };
      await on.open("jira");
      for (const [width, height] of [[1280, 900], [390, 844]] as const) {
        await page.setViewportSize({ width, height });
        const ends = await its.getByText("waits for a status", { exact: true }).evaluateAll((all) => all.map((one) => one.getBoundingClientRect().right));
        assert.equal(ends.length, 2);
        assert.ok(Math.abs(ends[0]! - ends[1]!) < 1, `they end at ${ends.join(" and ")}, at a width of ${width}`);
      }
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
        "4 comments, 2 files and up to 5 work items that only some may read stay in Jira. It can be fewer work items: for a while, Jira also counts those that were moved to another space. There can also be comments and files that Jira does not show to Brigade, and we cannot count those.",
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
