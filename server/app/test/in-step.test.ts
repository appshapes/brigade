// How a board of Trello stands that is here (work item 760): in step, behind, paused or cut off, what came, what is another here than there,
// and what stayed there; and what its owner does about it.

import assert from "node:assert/strict";
import { after, before, beforeEach, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { cardWords, isNobodys, lastOf } from "../src/core/elsewhere.ts";
import { coloursOf, heardFollowed, isNews, nextIn } from "../src/core/followed.ts";
import { allStays, allThere, alsoThere, apartName, apartSaid, askedSaid, barSaid, cameLine, cameSaid, isBehind, isCut, isUnclear, numberSaid, numbersSaid, standsOf, stayed, staysSaid, toolSaid, waitSaid, wordsThere } from "../src/core/in-step.ts";
import { hueOf } from "../src/core/look.ts";
import type { ApartFrom, BoardFollowed, FollowedAnswer, LeftThere } from "../src/shapes.ts";
import { TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, looksAgain, panel, Session, stopsTheClock, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone } from "./when.ts";

// Half past two in the zone of the test that runs.
let NOW: number;
let answer: { now: string };
beforeEach(() => {
  NOW = new Date(2026, 11, 30, 14, 30, 0).getTime();
  answer = { now: new Date(NOW).toISOString() };
});
const before_ = (minutes: number): string => new Date(NOW - minutes * 60_000).toISOString();
const here = (more: Partial<BoardFollowed> = {}): BoardFollowed => ({ id: "b", name: "Ferry app", link: "", by: "c1", since: before_(9000), is: "here", cards: 22, read: before_(0.4), ...more }) as BoardFollowed;
const of = (more: Partial<BoardFollowed>) => standsOf(here(more), answer, NOW, "You");
const theirs = { tool: "trello", by: "a1" };

inEachZone(test, "a board says when it was read, and since when it was not", () => {
  assert.deepEqual(of({ changed: before_(2) }), { is: "in step", title: "Ferry app is in step", says: "Read from Trello 24 seconds ago. The last change came 2 minutes ago." });
  assert.equal(of({}).says, "Read from Trello 24 seconds ago. Nothing has changed there since it came.");
  assert.match(of({ back: { at: before_(10), cards: 7 } }).says, /It was behind, and what changed on 7 cards came in at 2:20/);
  assert.doesNotMatch(of({ back: { at: before_(100), cards: 7 } }).says, /behind/);
  assert.equal(standsOf(here(), answer, NOW).is, "in step");
  // A minute that Trello did not answer is no news.
  assert.equal(of({ read: before_(2.5), held: "down" }).is, "in step");
  const behind = of({ read: before_(40), held: "down" });
  assert.equal(behind.is, "behind");
  assert.match(behind.title, /^Ferry app has been behind since 1:50/);
  assert.match(behind.says, /^Trello does not answer\. Brigade asks again every minute/);
  assert.match(of({ read: before_(60 * 30), held: "down" }).title, /behind since yesterday, 8:30/);
  // Every reason has words, one that this build does not know too.
  for (const held of ["refused", "busy", "late", "down", "too_large", "no_room", "hour", "failed", "another", undefined]) assert.ok(of({ read: before_(40), ...(held && { held }) } as Partial<BoardFollowed>).says.length > 20, held);
  assert.deepEqual([isBehind(here({ read: before_(40) }), answer), isBehind(here({ read: before_(40), paused: { by: "c1", since: before_(39) } }), answer)], [true, false]);
});

test("a number that the server gave names nobody, and one that somebody's machine gave does", () => {
  const what = "renumbered from 2743 to 10003";
  assert.equal(numberSaid({ what }), "renumbered from 2743, a number for cards on Trello, to 10003");
  assert.equal(numberSaid({ what: "renumbered from 10003 to 2743", theirs: { tool: "trello", old: true } }), "renumbered from 10003 to its card’s number on Trello, 2743");
  for (const one of [{ what, by: "Kim Ortiz" }, { what: `${what}; moved to Doing` }, { what: "created" }, { what, theirs: { tool: "trello" } }]) assert.equal(numberSaid(one), undefined);
});

test("why the numbers jump is said to everybody, and that they jump again", () => {
  assert.equal(numbersSaid([], true), undefined);
  assert.equal(numbersSaid([10_001], true), "Work made here is numbered from 10001 on, and a card keeps its number from Trello.");
  assert.equal(numbersSaid([10_001], false), "Work made here is numbered from 10001 on, and a card keeps its number from Trello where nothing here had it.");
  for (const isWhole of [true, false]) assert.equal(numbersSaid([10_001, 20_001], isWhole), "The cards on Trello have come near 10001, so work made here is numbered from 20001 on. What has a number keeps it.");
});

inEachZone(test, "one that could not be read since it came is behind, and one that went on after a pause was not", () => {
  const never = (more: Partial<BoardFollowed>) => {
    const { read: _, ...board } = here(more);
    return standsOf(board, answer, NOW);
  };
  const refused = never({ since: before_(40), held: "refused" });
  assert.match(refused.title, /^Ferry app has been behind since 1:50/);
  assert.match(refused.says, /^Trello does not let Brigade in/);
  assert.equal(never({ since: before_(1), held: "down" }).is, "asking");
  // Right after a start of the server nothing is known of it, and nothing is wrong.
  assert.equal(never({ since: before_(9000) }).is, "asking");
  const on = of({ read: before_(60 * 20), went_on: before_(0.5) });
  assert.deepEqual([on.is, on.title, on.says], ["asking", "Ferry app goes on", "Brigade is asking Trello what changed meanwhile."]);
  assert.match(of({ read: before_(60 * 20), went_on: before_(5), held: "down" }).title, /behind since 2:25/);
});

test("whoever does not own the team is told what an owner of it can do, and never to do it", () => {
  for (const is of ["taken_off", "added_again", "moved_away", "moved_back", "closed"] as const) {
    const { says } = standsOf(here({ cut: { is, since: before_(5) } }), answer, NOW, undefined, false);
    assert.doesNotMatch(says, /\byou\b|Add Brigade|Move the board/, is);
    if (is !== "closed") assert.match(says, /an owner of your team/i, is);
  }
});

test("the colours of labels go with the board that has them, and stay while the server has not read them", () => {
  const colours = (more: Partial<FollowedAnswer>) => (heardFollowed("colours", { workspace: "", now: before_(0), boards: [here()], let_go: 0, ...more }), coloursOf("colours"));
  assert.deepEqual([colours({ colours: { Bug: "red" } }), colours({}), colours({ colours: {} })], [{ Bug: "red" }, { Bug: "red" }, {}]);
  assert.deepEqual([colours({ colours: { Bug: "red" } }), colours({ boards: [] })], [{ Bug: "red" }, {}]);
});

inEachZone(test, "one that is not read any more says why, and what is to be done", () => {
  for (const [is, title, bar] of [
    ["taken_off", /^Brigade was taken off Ferry app yesterday, 8:30/, /^Brigade was taken off Ferry app on Trello yesterday, 8:30.+\.$/],
    ["added_again", /^Brigade was taken off Ferry app and added again$/, /added again\.$/],
    ["moved_away", /^Ferry app was moved to another workspace yesterday/, /^Ferry app was moved to another workspace on Trello yesterday/],
    ["moved_back", /^Ferry app is in its workspace again$/, /in its workspace on Trello again\.$/],
    ["closed", /^Ferry app was closed on Trello yesterday/, /^Ferry app was closed on Trello yesterday/],
    ["another", /^Ferry app is not read any more$/, /not read from Trello any more\.$/],
  ] as const) {
    const board = here({ cut: { is, since: before_(60 * 30) } as NonNullable<BoardFollowed["cut"]> });
    const stands = standsOf(board, answer, NOW);
    assert.equal(stands.is, "cut");
    assert.ok(isCut(board));
    assert.match(stands.title, title);
    assert.match(stands.says, /^(Everything is here as it was then|Whoever took it off|It was moved)/);
    // A closed board goes on by itself, and the others wait for a press.
    assert.equal(stands.back ?? false, !["closed", "another"].includes(is));
    assert.match(barSaid(board, NOW)[0], bar);
  }
  // Longer ago than yesterday the day says it.
  const ago = here({ cut: { is: "taken_off", since: before_(60 * 24 * 9) } });
  assert.match(standsOf(ago, answer, NOW).title, /^Brigade was taken off Ferry app on December 21(, 2026)?$/);
  assert.match(barSaid(ago, NOW)[0], /on December 21(, 2026)?\.$/);
  // A board of a workspace can have been made private as well, which Trello does not tell apart.
  assert.match(barSaid(ago, NOW, true)[0], /^Brigade cannot see Ferry app on Trello any more since December 21(, 2026)?\.$/);
  assert.equal(barSaid({ ...ago, cut: { ...ago.cut!, is: "added_again" } }, NOW, true)[0], "Brigade can see Ferry app on Trello again.");
  const paused = of({ paused: { by: "c1", since: before_(3) }, cut: { is: "taken_off", since: before_(1) } });
  assert.match(`${paused.title}. ${paused.says}`, /^Ferry app is paused\. You paused it today, 2:27/);
});

test("what is another here than there is said with both lists", () => {
  const one = (more: Partial<ApartFrom>): ApartFrom => ({ id: "1", number: 38, title: "T", here: "In progress", there: "Next up", state: "open", what: ["list"], ...more });
  assert.equal(apartSaid(one({})), "In progress here, Next up on Trello");
  assert.equal(apartSaid(one({ what: ["ended"], state: "done" })), "Done here, still in Next up on Trello");
  assert.equal(apartSaid(one({ what: ["tomorrow"] })), "Different here");
  assert.equal(apartSaid(one({ what: ["title", "person"] })), "Another title here, assigned to somebody else here");
  assert.deepEqual([apartName([one({})]), apartName([one({}), one({ what: ["text"] })])], ["Moved here and not on Trello", "Changed here and not on Trello"]);
  const card = { tool: "trello", stands: "open", list: "Next up" } as Parameters<typeof cardWords>[0];
  assert.deepEqual([cardWords(card, "In progress", [], "Next up"), cardWords(card, "In progress", []), cardWords(card, "Next up", [])], ["still in Next up", "in Next up there", ""]);
});

const HAS = { board: "Ferry app", list: "Doing", who: "Kim Ortiz", isYou: false };
test("why something does not go there is said of what it is", () => {
  const said = (["not_whole", "too_long"] as const).flatMap((why) => [staysSaid({ why, field: "title" }, HAS), staysSaid({ why, field: "text" }, HAS)]);
  assert.deepEqual(said, ["Its title is not whole here, so the one on Trello is left as it is.", "Its description is not whole here, so the one on Trello is left as it is.", "Its title is too long for Trello.", "Its description is too long for Trello."]);
  assert.equal(staysSaid({ why: "password" }, HAS), "A comment on it has what looks like a password, which stays here.");
  assert.equal(staysSaid({ why: "waits" }, HAS), "Trello has not answered yet. Its card comes after that, mostly within a few minutes.");
  const unclear = (on: string) => `Trello’s answer was lost, so it is not known whether this has a card on ${on}. Look there first: a card that is there comes here as a work item of its own. If there is none, make one.`;
  assert.equal(staysSaid({ why: "unclear", on: "Quays" }, HAS), unclear("Quays"), "the board that was asked, wherever it goes now");
  assert.equal(staysSaid({ why: "unclear" }, HAS), unclear("Ferry app"));
  assert.equal(staysSaid({ why: "not_made", on: "Quays" }, HAS), "It has no card yet, and Brigade does not know why. Look on Quays first: a card that is there comes here as a work item of its own. If there is none, make one.");
  assert.equal(askedSaid({ why: "not_made" }), "It has no card yet, and Brigade does not know why. Open it to look, and to make one.");
  assert.equal(staysSaid({ why: "no_card" }, HAS), "Its title is only a line or a link, and Trello makes something else of that than a card. With another title it gets one.");
  assert.equal(staysSaid({ why: "full" }, HAS), "It can take no more changes, so it gets no card.");
  assert.equal(staysSaid({ why: "refused", field: "state" }, HAS), "Trello did not take the change. It is tried again within the hour.");
  assert.equal(staysSaid({ why: "tomorrow" }, HAS), "It is another on Trello.");
  const both = [{ why: "nobody_there", field: "person" }, { why: "no_list", field: "list" }, { why: "no_list", field: "state" }] as const;
  assert.equal(allStays(both, HAS), "Kim Ortiz is not on Ferry app. No list on Ferry app goes with “Doing”.");
  assert.equal(allStays(both.slice(0, 1), { ...HAS, isYou: true }), "You are not on Ferry app.");
  assert.equal(allStays(both.slice(0, 1), { ...HAS, who: undefined }), "", "somebody took it off them since");
});

test("it is unclear whether something has a card until somebody says what is to be done", () => {
  const to = { goes_to: { board_id: "b", board: "Ferry app" } };
  const said = "2026-12-30T10:00:00Z";
  const one = { why: "unclear", goes_to_at: said } as const;
  assert.equal(isUnclear(one, { ...to, goes_to_at: said }), true);
  assert.equal(isUnclear(one, { ...to, goes_to_at: "2026-12-30T10:00:05Z" }), false);
  assert.equal(isUnclear(one, to), false, "in this tab a moment ago");
  assert.equal(isUnclear({ why: "unclear" }, {}), true, "it goes by the team's switch");
  assert.equal(isUnclear({ why: "unclear" }, { ...to, goes_to_at: said }), false);
  assert.equal(isUnclear({ ...one, why: "not_made" }, { ...to, goes_to_at: said }), true);
  assert.equal(isUnclear({ ...one, why: "not_made" }, { ...to, goes_to_at: "2026-12-30T10:00:05Z" }), false);
  assert.equal(isUnclear({ why: "waits" }, {}), false);
  assert.equal(waitSaid(12), "12 work items wait for their cards. Trello has not answered yet. They come after that, mostly within a few minutes.");
});

test("whoever goes by another name there has it behind their own", () => {
  const who = (name: string, there: string) => alsoThere({ name, elsewhere: [{ tool: "trello", id: "1", name: there }] }, "trello");
  assert.deepEqual([who("dana", "danawhitfield"), who("Mira Lund", "miralund"), who("Mira Lund", "mira_lund7"), who("Sam 2", "sam2")], ["@danawhitfield", undefined, undefined, undefined]);
  assert.equal(alsoThere({ name: "Kim" }, "trello"), undefined);
  // The number that tells two of one name apart is nobody's way to sign in.
  const two = allThere(["1", "2"].map((id) => ({ id, name: `Mira Lund (Jira ${id})`, labels: [], not_here: true as const, elsewhere: [{ tool: "jira", id, name: `Jira ${id}`, shown: "Mira Lund" }] })), "jira");
  assert.deepEqual(two.map(({ name, also, who }) => [name, also, who]), [1, 2].map((nth) => [`Mira Lund (Jira ${nth})`, undefined, `Mira Lund (Jira ${nth})`]));
});

test("of two who are shown by one name there each has what they sign in with, also where that says no more", () => {
  const person = (id: string, shown: string, username: string, name = shown) => ({ id, name, labels: [], not_here: true as const, elsewhere: [{ tool: "trello", id, name: username, shown }] });
  const all = allThere([person("1", "Mira Lund", "miralund"), person("2", "mira lund", "mira.lund"), person("3", "Jonas Beck", "jonasbeck"), person("4", "Kim", "ferry-kim")], "trello");
  assert.deepEqual(all.map(({ id, also, who }) => [id, also, who]), [
    ["3", undefined, "Jonas Beck"], ["4", "@ferry-kim", "Kim"], ["2", "@mira.lund", "mira lund (mira.lund)"], ["1", "@miralund", "Mira Lund (miralund)"],
  ]);
});

test("what came is said as somebody says it", () => {
  for (const [what, said] of [
    ["commented", "commented"],
    ["moved to In progress", "moved it to In progress"],
    ["created in Todo; assigned to Dana", "added it to Todo and assigned it to Dana"],
    ["description changed", "changed the description"],
    ["comment deleted on Trello", "deleted a comment"],
    ["archived on Trello; ended: done", "archived it"],
    ["deleted on Trello; closed", "deleted it"],
    ["changed on Trello", "changed the card"],
    ["tagged Bug, App", "tagged it Bug, App"],
    ["something of tomorrow", "something of tomorrow"],
    ["reopened; is open again on Trello", "opened it again"],
    ["retitled; title settled", "changed the title"],
    ["title settled", "title settled"],
  ] as const) assert.equal(cameSaid({ what, theirs }), said);
  // What nobody is named for stands alone where the tool did it, and nobody opened what came back with its version.
  const jira = { tool: "jira" };
  assert.deepEqual([
    cameLine({ what: "cannot be read in Jira any more; closed", theirs: jira }, undefined),
    cameLine({ what: "is shown only to some people in Jira; closed", theirs: jira }, undefined),
    cameLine({ what: "reopened", theirs: jira }, undefined),
    cameLine({ what: "placed in Done; reopened", theirs: jira }, undefined),
    cameLine({ what: "moved to Doing; reopened", theirs: jira }, undefined),
    cameLine({ what: "reopened", theirs: jira }, "Kim Ortiz"),
    cameLine({ what: "commented", theirs: jira }, undefined),
  ], ["In Jira: cannot be read any more; closed here", "In Jira: shown only to some people; closed here", "It is on the lists again", "It is on the lists again", "Somebody moved it to Doing and opened it again", "Kim Ortiz opened it again", "Somebody commented"]);
  // A move to another space is one thing that somebody did, and not three.
  for (const [what, said] of [
    ["put in a project; moved to the space Quay app in Jira; is QUAY-21 in Jira now", "Somebody moved it to the space Quay app (now QUAY-21)"],
    ["moved to To Do; put in a project; moved to the space Quay app in Jira; is QUAY-21 in Jira now", "Somebody moved it to the space Quay app (now QUAY-21) and moved it to To Do"],
    ["is WHARF-7 in Jira now", "In Jira: its key is WHARF-7 now"],
    ["moved to To Do; is WHARF-7 in Jira now", "In Jira: its key is WHARF-7 now; moved to To Do"],
    ["put in a project", "Somebody put it in a project"],
    ["taken out of its project", "Somebody took it out of its project"],
    ["closed; moved to a space that is not followed in Jira", "Somebody ended it and moved it to a space that is not followed"],
  ] as const) assert.equal(cameLine({ what, theirs: jira }, undefined), said);
  // Work that ends or is back with what it is part of there says why, where that is known.
  const line = (what: string, name?: string) => cameLine({ what, theirs: jira }, name);
  for (const [what, said] of [
    ["reopened; its version is not out now in Jira", "In Jira: its version is not out now; reopened here"],
    ["placed in Done; reopened; its version is not out now in Jira", "In Jira: its version is not out now; reopened here"],
    ["reopened; its epic is not done now in Jira", "In Jira: its epic is not done now; reopened here"],
    ["ended: done; its version is out in Jira", "In Jira: its version is out; done here"],
    ["ended: done; its epic is done in Jira", "In Jira: its epic is done; done here"],
    ["ended: done; finished for 14 days in Jira", "In Jira: finished for 14 days; done here"],
    // It had been opened here before.
    ["its version is not out now in Jira", "In Jira: its version is not out now"],
    ["ended: done", "It ended here, as done"],
    ["placed in Done; ended: done", "It ended here, as done"],
    ["ended: dropped", "It ended here, as dropped"],
    ["said that it is for no release now", "In Jira: it is for no release now"],
    ["said which release it is for", "In Jira: it is for a release now"],
  ] as const) assert.equal(line(what), said);
  // The same in the work item's history and on Home; with a name it stays what somebody said, and what came with the space is no news.
  const what = "said that it is for no release now";
  assert.equal(toolSaid({ what, theirs: jira }), "In Jira: it is for no release now");
  assert.deepEqual([toolSaid({ what, by: "Kim Ortiz", theirs: jira }), toolSaid({ what, theirs: { ...jira, old: true } }), toolSaid({ what: "created in Doing; said which release it is for", theirs: jira })], [undefined, undefined, undefined]);
  assert.deepEqual([line(what, "Kim Ortiz"), wordsThere(what, jira, "Kim Ortiz")], [`Kim Ortiz ${what}`, what]);
  assert.equal(line("ended: done", "Kim Ortiz"), "Kim Ortiz ended it");
  assert.equal(line("placed in Done", "Kim Ortiz"), "Kim Ortiz gave it another place");
  // Beside a name that says where that was, it is not said twice.
  assert.equal(wordsThere("moved to Done; archived on Trello", theirs, "Kim"), "moved to Done; archived");
});

test("what stayed there stands card by card, and the rest by its reason", () => {
  const left = (one: Partial<LeftThere>): LeftThere => ({ why: "files", board: "Ferry app", count: 1, ...one });
  assert.deepEqual(stayed([]), []);
  const all = stayed([
    left({ why: "lines", count: 31 }), left({ why: "due_dates" }), left({ why: "our_lists", of: ["ferry-7Q2K"] }), left({ why: "long_text", card: 60, title: "Long", count: 9000 }),
    left({ why: "password", card: 48, title: "Test shop login" }), left({ why: "too_many_labels", card: 48, title: "Test shop login", count: 2 }),
  ]);
  assert.deepEqual(all.map(({ card, title, says }) => [card, title, says]), [
    [48, "Test shop login", "A password in it was left out. Nobody here can read it.\n2 more labels are on it than a work item can have."],
    [60, "Long", "There is no room here for all of its text. The rest is on Trello."],
    [undefined, "31 separators between cards", "They stay on Trello."],
  ]);
  assert.ok(all[0]!.isPassword);
  const rest = stayed([left({ why: "strangers", name: "Kim Ortiz", count: 3 }), left({ why: "unassigned", name: "Kim Ortiz", count: 2 }), left({})]);
  assert.deepEqual(rest.map(({ title, says }) => `${title}. ${says}`), [
    "3 comments by Kim Ortiz. Only on Trello, because whoever wrote there is not on that board.",
    "2 cards of Kim Ortiz. Assigned to nobody here, because whoever has them on Trello did not come along.",
    "Files. They stay on Trello. A card that has some says so, with a link.",
  ]);
});

test("that the server's clock went on is no news, and whoever looks at the page hears sooner", () => {
  const said: FollowedAnswer = { workspace: "", now: before_(1), boards: [here()], let_go: 0 };
  heardFollowed("t", said);
  assert.deepEqual([isNews("t", { ...said, now: before_(0) }), isNews("t", { ...said, let_go: 1 }), isNews("other", said)], [false, true, true]);
  assert.deepEqual([nextIn(said, false, 0), nextIn(said, false, 0, true), nextIn({ ...said, boards: [] }, false, 0, true)], [60_000, 10_000, 60_000]);
});

test("a line of the history names nobody only when it says nothing but that a match was put right", () => {
  const theirs = { tool: "trello", old: true as const };
  const said = "an owner of the team said that Kim on Trello is Dana";
  const of = (what: string) => ({ at: "", by: "Mira", what, theirs });
  assert.deepEqual([said, `${said}; assigned to Dana`, `${said}; ${said}`, `${said}; retitled`, "assigned to Dana"].map((what) => isNobodys(of(what))), [true, true, true, false, false]);
  assert.equal(isNobodys({ what: said }), false);
  assert.equal(lastOf([of("retitled"), of(said)])?.what, "retitled");
  assert.equal(lastOf([]), undefined);
});

test("what the server did there for somebody here is not what happened last, and what somebody there did is", () => {
  const theirs = { tool: "trello", old: true as const };
  const kim = { at: "1", by: "Kim", what: "ended: done" };
  const echo = { at: "2", by: "", what: "archived on Trello", theirs };
  assert.equal(lastOf([kim, echo, { ...echo, what: "marked complete on Trello" }]), kim);
  const opened = { at: "3", by: "", what: "is open again on Trello", theirs: { tool: "trello" } };
  assert.equal(lastOf([kim, echo, opened]), opened);
  const number = { ...echo, what: "renumbered from 7 to 3" };
  assert.equal(lastOf([kim, number]), number);
  // A card that came with its board has nothing else.
  assert.equal(lastOf([echo]), echo);
});

for (const name of BROWSERS) describe(`a Trello board that is here, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  /** The board has come, and somebody looks at the page of it. */
  async function start(owns = true) {
    const on = await Session.start({ browser });
    for (const name of ["trello", "files"]) on.server.switches.trials.set(`${TEAMS.ours} ${name}`, "everybody");
    on.server.switches.fileBytes = 25_000_000;
    Object.assign(on.server.switches, { look: "empty", owns: true });
    on.server.switches.brings.cards = 22;
    const page = await on.open(`trello?board=${THERE.id}`);
    await page.locator(".look").getByRole("button", { name: "Bring it here" }).click();
    await page.locator(".told").getByText("Ferry app is here").waitFor();
    on.server.switches.owns = owns;
    return { on, page };
  }
  const its = (page: Page) => page.locator(".page.trello");
  const line = (page: Page) => page.locator(".side").getByRole("link", { name: /^Trello/ });
  const ago = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString();

  test("its owner has it wait and go on", async () => {
    const { on, page } = await start();
    try {
      await on.open("trello");
      await its(page).getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      await its(page).getByRole("button", { name: "Pause" }).click();
      await its(page).getByRole("heading", { name: "Ferry app is paused" }).waitFor();
      await its(page).getByText(/^You paused it today/).waitFor();
      assert.equal(await line(page).locator(".dot").count(), 0);
      await its(page).getByRole("button", { name: "Go on" }).click();
      await its(page).getByRole("heading", { name: "Ferry app is in step" }).waitFor();
    } finally {
      await on.end();
    }
  });

  const FILES = { is: "unsaid", files: 7, cards: 5, bytes: 465_000, here: 0, here_bytes: 0, room: 4_800_000_000, most: 25_000_000 } as const;
  const wait = (page: Page) => page.locator(".files-wait");
  const files = (page: Page) => its(page).locator(".files-come");

  test("an owner sees on Home that files will come, which begins the day, and can have them come at once", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.stands = { files: { ...FILES } };
      await on.open("home");
      await wait(page).getByText("7 files come from Ferry app tomorrow").waitFor();
      await wait(page).getByText("On 5 open cards at Trello, 465 KB together.").waitFor();
      await until(() => switches.stands.files?.is === "seen", "the server was told that an owner saw it");
      await wait(page).getByRole("link").click();
      await files(page).getByText("7 files on 5 open cards, 465 KB together. They begin to come tomorrow.").waitFor();
      assert.ok(await files(page).getByRole("switch", { name: /^Files come too/ }).isChecked());
      await page.goBack();
      await wait(page).getByRole("button", { name: "Bring them now" }).click();
      // The line says what became of it until they leave the page, and counts no more.
      await wait(page).getByText("7 files come from Ferry app now").waitFor();
      await wait(page).getByText("You said so.").waitFor();
      assert.equal(await wait(page).getByRole("button").count(), 0);
      switches.stands = { files: { ...switches.stands.files!, here: 3, here_bytes: 180_000 } };
      await on.open("trello");
      await files(page).getByText("3 of 7 files are here, 180 of 465 KB. The others come one after the other.").waitFor();
      await files(page).getByRole("switch").click();
      await files(page).getByText("3 files are here and stay. 4 more stay on Trello, and so does what is attached there later.").waitFor();
      assert.equal(await files(page).getByRole("switch").isChecked(), false);
      await on.open("home");
      await page.getByRole("heading", { name: "Home" }).waitFor({ state: "attached" });
      assert.equal(await wait(page).count(), 0);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "the day begins once the words are in an owner's window, not where they stand further down", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.stands = { files: { ...FILES } };
      await page.setViewportSize({ width: 1000, height: 300 });
      await on.open("trello");
      const words = files(page).getByText("They come a day after an owner has seen this.");
      await words.waitFor();
      // Two looks of the browser, after which it has said what is in the window.
      const looks = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done)))));
      await looks();
      assert.ok(await words.evaluate((is) => is.getBoundingClientRect().top > innerHeight), "the words stand further down");
      assert.deepEqual([on.server.asked.get("files-come") ?? 0, switches.stands.files?.is], [0, "unsaid"]);
      await words.scrollIntoViewIfNeeded();
      await until(() => switches.stands.files?.is === "seen", "the server was told that an owner saw it");
    } finally {
      await on.end();
    }
  });

  test("of a board that waits Home says nothing of its files, and begins no day", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.stands = { files: { ...FILES }, paused: { by: on.board().people[0]!.id, since: ago(60) } };
      await on.open("home");
      await until(() => (on.server.asked.get("followed") ?? 0) > 0, "Home knows of the board");
      await line(page).waitFor();
      assert.deepEqual([await wait(page).count(), on.server.asked.get("files-come") ?? 0, switches.stands.files?.is], [0, 0, "unsaid"]);
    } finally {
      await on.end();
    }
  });

  test("more files than there is room for wait for an owner's word, and no day begins", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.stands = { files: { ...FILES, files: 1230, cards: 410, bytes: 6_100_000_000 } };
      await on.open("trello");
      await files(page).getByText(/There is room here for 4\.8 GB of them\. Turn this on/).waitFor();
      assert.equal(await files(page).getByRole("switch").isChecked(), false);
      assert.equal(await files(page).getByRole("button").count(), 0);
      await on.open("home");
      await wait(page).getByText("1,230 files on Ferry app are more than there is room for").waitFor();
      assert.equal(switches.stands.files?.is, "unsaid");
      await wait(page).getByRole("button", { name: "Leave them on Trello" }).click();
      await wait(page).getByText("1,230 files stay on Trello").waitFor();
      assert.equal(switches.stands.files?.is, "no");
    } finally {
      await on.end();
    }
  });

  test("a file that cannot come is said at its work item, and whoever is no owner has nothing to press", async () => {
    const { on, page } = await start(false);
    try {
      const { switches } = on.server;
      const film = { why: "too_large", count: 1, files: [{ name: "drone.mov", size: 31_000_000 }] };
      switches.stands = { files: { ...FILES, is: "yes", items: [{ number: 41, coming: 2, stay: [film] }] }, left: [{ why: "files", board: THERE.id, count: 9 }] };
      await on.open("trello");
      const none = its(page).getByRole("region", { name: "What did not come" });
      await none.getByText("drone.mov stays on Trello: it has 31 MB, and this server takes files up to 25 MB.").waitFor();
      assert.equal(await none.getByText(/A card that has some says so/).count(), 0);
      await files(page).getByText("They come one after the other.").waitFor();
      assert.equal(await files(page).getByRole("switch").count(), 0);
      await none.getByRole("link").first().click();
      const left = panel(page).getByRole("list", { name: "Files that are not here" });
      await left.getByText("2 files are on their way from Trello.").waitFor();
      const lines = await left.getByRole("listitem").allInnerTexts();
      assert.deepEqual(lines.map((line) => line.replace(/\s+/g, " ").trim()), ["drone.mov It stays on Trello: it has 31 MB, and this server takes files up to 25 MB.", "2 files are on their way from Trello."]);
      assert.match((await left.getByRole("link", { name: /^drone\.mov/ }).getAttribute("href"))!, /^https:\/\/trello\.com\/c\//);
      assert.equal(await left.getByRole("link").count(), 1, "what is on its way is no way to the card");
      assert.equal(await left.getByText(/^It stays on Trello/).evaluate((says) => getComputedStyle(says).whiteSpace), "normal", "the whole reason is seen");
      await on.open("home");
      assert.equal(await wait(page).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("everybody sees in the side bar that it is behind, and nobody is held up", async () => {
    const { on, page } = await start(false);
    try {
      on.server.switches.stands = { read: ago(40), held: "down" };
      await on.open("board");
      await line(page).locator(".dot.is-late").waitFor();
      assert.match(await line(page).innerText(), /Trello\s*, behind/);
      assert.equal(await page.locator(".state-bar").filter({ hasText: "Ferry app" }).count(), 0);
      await line(page).click();
      await its(page).getByRole("heading", { name: /^Ferry app has been behind since/ }).waitFor();
      assert.equal(await its(page).getByRole("button", { name: /Pause|Let go/ }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("one that Brigade was taken off is brought back by its owner, who is told over every page", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.stands = { cut: { is: "taken_off", since: ago(5) } };
      switches.unready = "not_there";
      await on.open("board");
      await line(page).locator(".dot.stopped").waitFor();
      const bar = page.locator(".state-bar").filter({ hasText: /Brigade was taken off Ferry app on Trello (to|yester)day/ });
      await bar.getByRole("button", { name: "See to it" }).click();
      await its(page).getByRole("heading", { name: /^Brigade was taken off Ferry app (to|yester)day/ }).waitFor();
      await bar.waitFor({ state: "detached" });
      await its(page).getByRole("button", { name: "Bring it back" }).click();
      // What is to be done there first is said with the address, and the same press goes on after it.
      await dialog(page).getByText("Brigade is not on that board on Trello. Add it there first.").waitFor();
      await dialog(page).getByText("brigade@ferry.example").waitFor();
      switches.unready = undefined;
      await dialog(page).getByRole("button", { name: "Bring it back" }).click();
      await dialog(page).waitFor({ state: "detached" });
      await its(page).getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      await line(page).locator(".dot").waitFor({ state: "detached" });
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "whoever has shown that a board is theirs is told to press once more, and nothing else", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.stands = { cut: { is: "added_again", since: ago(5) } };
      switches.unready = "not_shown";
      switches.trello = { word: "ferry-7Q2K" };
      await on.open("trello");
      await its(page).getByRole("button", { name: "Bring it back" }).click();
      await dialog(page).getByText("ferry-7Q2K").waitFor();
      assert.equal(await dialog(page).getByText("Add Brigade to").count(), 0);
      assert.equal(await dialog(page).locator(".its-change").count(), 0);
      const under = await dialog(page).locator(".to-do").evaluate((one) => one.querySelector(".to-copy")!.getBoundingClientRect().top - one.querySelector("p")!.getBoundingClientRect().bottom);
      assert.ok(under >= 5.5, `the name stands ${under} px under what is said of it`);
      switches.trello = { word: "ferry-3D4W" };
      await dialog(page).getByText("ferry-3D4W", { exact: true }).waitFor();
      await dialog(page).locator(".its-change", { hasText: "If you made a list with the name from before, rename it to this one." }).waitFor();
      // Made on another board, it says nothing of this one: another name is asked for, and how to go on is said.
      const isYours = dialog(page).getByText("We see that it is yours.");
      const quays = { ...THERE, id: "6b3444be92b17fd20739d7cb", name: "Quays" };
      switches.trello = { boards: [quays] };
      await dialog(page).getByText("ferry-4M7X", { exact: true }).waitFor();
      switches.trello = { boards: [quays], word: "ferry-5T8N" };
      await dialog(page).getByText("ferry-5T8N", { exact: true }).waitFor();
      await dialog(page).locator(".its-change", { hasText: "We do not see your list on Ferry app, so this is a new name. Make the list on Ferry app itself, not on another board." }).waitFor();
      assert.equal(await dialog(page).locator(".its-change").count(), 1);
      assert.equal(await isYours.count(), 0);
      await dialog(page).getByRole("status").filter({ hasText: "so this is a new name: ferry-5T8N." }).waitFor();
      switches.trello = { boards: [quays, THERE] };
      await isYours.waitFor();
      assert.equal(await dialog(page).getByText(/Add Brigade to|cannot tell/).count(), 0);
      switches.unready = undefined;
      await dialog(page).getByRole("button", { name: "Bring it back" }).click();
      await its(page).getByRole("heading", { name: "Ferry app is in step" }).waitFor();
    } finally {
      await on.end();
    }
  });

  test("whoever does not own the team is told of one that was taken off on its page alone", async () => {
    const { on, page } = await start(false);
    try {
      on.server.switches.stands = { cut: { is: "moved_away", since: ago(5) } };
      await on.open("board");
      await line(page).locator(".dot.stopped").waitFor();
      assert.equal(await page.locator(".state-bar").filter({ hasText: "Ferry app" }).count(), 0);
      await line(page).click();
      await its(page).getByText("Everything is here as it was then, and can be worked on. An owner of your team can see to it.").waitFor();
      assert.equal(await its(page).getByRole("button", { name: "Bring it back" }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("its owner lets what changes here go there after reading who reads it, and stops it again", async () => {
    const { on, page } = await start();
    try {
      await on.open("trello");
      const part = its(page).getByRole("region", { name: "Changes made here" });
      await part.getByRole("heading", { name: "Changes made here stay here" }).waitFor();
      const lets = part.getByRole("button", { name: "Let them go to Trello…" });
      await lets.click();
      const asks = dialog(page);
      assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Not now");
      const words = (await asks.innerText()).replace(/\s+/g, " ");
      for (const one of ["Everybody who can read Ferry app on Trello reads it", "What ends here is archived there. A release that ends many work items archives as many cards.", "What was changed here before now does not go there"]) assert.ok(words.includes(one), one);
      await page.keyboard.press("Enter");
      await asks.waitFor({ state: "detached" });
      assert.equal(on.server.asked.get("write-back") ?? 0, 0, "nothing was asked for");
      await until(() => lets.evaluate((of) => of === document.activeElement), "whoever changed their mind is where they were");
      // What is in the way is said where it was pressed.
      on.server.switches.noWrite = "key_only_reads";
      await lets.click();
      await asks.getByRole("button", { name: "Let them go there" }).click();
      await asks.getByRole("alert").getByText("This server's key may only read at Trello.").waitFor();
      on.server.switches.noWrite = undefined;
      await asks.getByRole("button", { name: "Let them go there" }).click();
      await part.getByRole("heading", { name: "Changes made here go to Ferry app" }).waitFor();
      assert.match(await part.innerText(), /everybody who can read that board there reads it\. You allowed it on /);
      await part.getByRole("button", { name: "Stop sending changes…" }).click();
      await asks.getByRole("button", { name: "Stop sending them" }).click();
      await part.getByRole("heading", { name: "Changes made here stay here" }).waitFor();
      await until(() => lets.evaluate((of) => of === document.activeElement), "the button that stands there now");
    } finally {
      await on.end();
    }
  });

  test("a board that waits or is cut off says what becomes of the changes made here", async () => {
    const { on, page } = await start();
    try {
      const writes = { by: "somebody", since: ago(60) };
      const { switches } = on.server;
      switches.stands = { writes };
      await stopsTheClock(page);
      await on.open("trello");
      const part = its(page).getByRole("region", { name: "Changes made here" });
      const stops = part.getByRole("button", { name: "Stop sending changes…" });
      const stands = async (heading: string, says: string, buttons: number) => {
        await part.getByRole("heading", { name: heading, exact: true }).waitFor();
        await part.getByText(says).waitFor();
        assert.equal(await part.getByRole("button").count(), buttons, heading);
      };
      await stands("Changes made here go to Ferry app", "everybody who can read that board there reads it", 1);
      switches.stands = { writes, paused: { by: "somebody", since: ago(5) } };
      await looksAgain(page);
      await stands("Changes made here wait", "While Ferry app is paused nothing goes there.", 1);
      switches.stands = { writes: { ...writes, bar: "key_only_reads" } };
      await looksAgain(page);
      await stands("Changes made here wait", "They go to Ferry app once Brigade may write there again.", 1);
      switches.stands = { writes: { ...writes, bar: "board_only_reads" } };
      await looksAgain(page);
      await stands("Changes made here wait", "They go to Ferry app once Brigade may write there again.", 1);
      // Whom to ask stands once, at the top, and the way there has its sign.
      await its(page).getByRole("heading", { name: "Brigade may only read Ferry app now" }).waitFor();
      await its(page).getByText("What changes on Trello comes here. What is changed here waits. An admin of that board on Trello can let Brigade change it.").waitFor();
      // Nothing is lost there, so the sign and the way there are amber.
      await page.locator(".its-state.is-moving").getByRole("heading", { name: "Brigade may only read Ferry app now" }).waitFor();
      await line(page).locator(".dot.is-late").waitFor();
      assert.match(await line(page).innerText(), /Trello\s*, changes wait/);
      await stops.click();
      await dialog(page).getByText("What went to Trello stays there, and what changes there goes on coming here.").waitFor();
      await dialog(page).getByText("What waits here does not go there any more.").waitFor();
      await page.keyboard.press("Escape");
      switches.stands = { writes, cut: { is: "closed", since: ago(5) } };
      await looksAgain(page);
      await stands("Changes made here wait", "goes once it is open again.", 1);
      // The board is cut off while its owner reads the question: the button is gone, and the page is still where they were.
      await stops.click();
      await dialog(page).getByText("What waits here does not go there any more.").waitFor();
      await dialog(page).getByText("What went to Trello stays there.", { exact: false }).waitFor();
      assert.equal(await dialog(page).getByText("goes on coming here").count(), 0, "nothing comes from a board that is closed");
      switches.stands = { writes, cut: { is: "taken_off", since: ago(1) } };
      await looksAgain(page);
      await part.getByRole("heading", { name: "Changes made here stay here", exact: true }).waitFor();
      await dialog(page).getByRole("heading", { name: "Stop sending changes to Ferry app?" }).waitFor();
      assert.equal(await dialog(page).getByText("What waits here does not go there any more.").count(), 0, "nothing waits");
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
      await stands("Changes made here stay here", "Once the board is back, an owner of the team can let changes go there again.", 0);
      // The focus goes there with the next picture, which a clock that stands does not draw.
      await page.clock.runFor(100);
      await until(() => page.evaluate(() => document.activeElement?.textContent === "Changes made here stay here"), "the heading where the button was");
    } finally {
      await on.end();
    }
  });

  test("what does not go there says why, on its board's page and on itself", async () => {
    const { on, page } = await start(false);
    try {
      const [one, other] = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.elsewhere);
      const apart = [one!, other!].map(({ id, number, title }) => ({ id, number, title, here: "Doing", there: "Next up", state: "open" as const, what: ["list"] }));
      on.server.switches.stands = { writes: { by: one!.id, since: ago(60) }, apart, apart_count: 2, stays: [{ number: one!.number, why: "no_list", field: "list" }, { number: one!.number, why: "too_long" }] };
      await on.open("trello");
      const part = (name: string) => its(page).getByRole("region", { name });
      assert.match(await part("Changes made here").innerText(), /An owner of the team allowed it on/);
      assert.equal(await part("Changes made here").getByRole("button").count(), 0, "an owner's alone");
      const list = on.board().lists.find(({ key }) => key === one!.list)!.name;
      const says = `No list on Ferry app goes with “${list}”. A comment on it is too long for Trello.`;
      await part("Does not go to Trello").getByText(says).waitFor();
      assert.equal(await part("Moved here and not on Trello").getByRole("listitem").count(), 1, "each stands in one place");
      await part("Does not go to Trello").getByRole("link").click();
      await panel(page).getByText(`Does not go to Trello: ${says}`).waitFor();
    } finally {
      await on.end();
    }
  });

  test("what came, what was moved here and what stayed there open their work items", async () => {
    const { on, page } = await start();
    try {
      const all = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.elsewhere);
      const [moved, said] = all;
      const of = ({ id, number, title }: (typeof all)[number]) => ({ id, number, title });
      on.server.switches.stands = { changed: ago(2), apart: [{ ...of(moved!), here: "Doing", there: "Next up", state: "open", what: ["list"] }], apart_count: 1, left: [{ why: "password", board: "Ferry app", card: moved!.number, title: moved!.title, count: 1 }] };
      on.server.switches.came = [{ ...of(said!), board: THERE.id, at: ago(2), by: "Mira Lund, on Trello", theirs, what: "commented" }];
      on.server.switches.colours = { [moved!.tags![0]!]: "red" };
      await on.open("board");
      // A label has the colour here that it has there.
      const dot = page.locator(`[data-id="${moved!.id}"] .tag .dot`).first();
      await until(async () => (await dot.evaluate((of) => (of as HTMLElement).style.getPropertyValue("--hue"))) === String(hueOf("red")), "it is red");
      await on.open("trello");
      const part = (name: string) => its(page).getByRole("region", { name });
      await part("What came").getByText("Mira Lund commented").waitFor();
      await part("What did not come").getByText("A password in it was left out. Nobody here can read it.").waitFor();
      await part("Moved here and not on Trello").getByRole("link", { name: new RegExp(`^${moved!.number} `) }).click();
      await page.getByText(", still in Next up").waitFor();
      await until(async () => page.url().includes(moved!.id), "the work item is open");
    } finally {
      await on.end();
    }
  });

  const row = (page: Page, name: string) => its(page).locator(".who-is-who li").filter({ hasText: name });
  /** The owner opens the choice of somebody there and takes one of it. */
  async function choose(page: Page, who: string, name: string) {
    await row(page, who).getByRole("button").click();
    await page.getByRole("dialog", { name: `Who ${who} is` }).getByRole("option", { name }).click();
  }

  test("an owner puts right who somebody there is, and what the cards gave them goes along", async () => {
    const { on, page } = await start();
    try {
      const { people, held } = on.board();
      const dana = people.find(({ name, not_here }) => !not_here && name.startsWith("dana"))!;
      const pat = people.find(({ name, not_here }) => !not_here && name.startsWith("pat"))!;
      const its_ = [...held.values()].filter(({ whole }) => whole.assignee_id === dana.id && whole.elsewhere).map(({ whole }) => whole.id);
      assert.ok(its_.length > 1, "she has work from there");
      await on.open("trello");
      await row(page, "Dana Whitfield").waitFor();
      const before = await its(page).locator(".who-is-who li").evaluateAll((all) => all.map(({ id }) => id));
      await choose(page, "Dana Whitfield", "pat");
      await dialog(page).getByRole("heading", { name: "Change who Dana Whitfield on Trello is?" }).waitFor();
      await dialog(page).getByText(`${its_.length} work items go from dana to pat. What Trello gives to this person later is pat’s too. What somebody here gave to dana stays dana’s. You can change this again.`).waitFor();
      // Enter alone changes nothing.
      assert.ok(await dialog(page).getByRole("button", { name: "No", exact: true }).evaluate((of) => of === document.activeElement));
      await page.keyboard.press("Enter");
      await dialog(page).waitFor({ state: "detached" });
      assert.match(await row(page, "Dana Whitfield").innerText(), /is dana/);
      await choose(page, "Dana Whitfield", "pat");
      await dialog(page).getByRole("button", { name: "Yes, it is pat" }).click();
      await its(page).getByText("Dana Whitfield on Trello is pat now.").waitFor();
      await until(async () => /is pat/.test(await row(page, "Dana Whitfield").innerText()), "the row says so");
      // The row is where it was, and whoever pressed it is still there.
      assert.deepEqual(await its(page).locator(".who-is-who li").evaluateAll((all) => all.map(({ id }) => id)), before);
      assert.ok(await row(page, "Dana Whitfield").evaluate((of) => of.contains(document.activeElement)));
      assert.ok(its_.every((id) => held.get(id)!.whole.assignee_id === pat.id));

      await choose(page, "Dana Whitfield", "Not in the team");
      await dialog(page).getByText(/go from pat to Dana Whitfield on Trello, who is not in the team\. What somebody here gave to pat stays pat’s\./).waitFor();
      await dialog(page).getByRole("button", { name: "Yes, not in the team" }).click();
      await its(page).getByText("Dana Whitfield on Trello is not in the team now.").waitFor();
      // Until the page is opened again, also of somebody who is not in the team now.
      assert.deepEqual(await its(page).locator(".who-is-who li").evaluateAll((all) => all.map(({ id }) => id)), before);
      assert.ok(await row(page, "Dana Whitfield").evaluate((of) => of.contains(document.activeElement)));
      await until(async () => /not in the team/.test(await row(page, "Dana Whitfield").innerText()), "the row says so");
      // Its history says it, and names nobody before that.
      await on.open(`board/${its_[0]}`);
      const said = page.locator(".story .event");
      const last = said.filter({ hasText: "An owner of the team said that Dana Whitfield on Trello is not in the team; assigned to Dana Whitfield on Trello" });
      await last.waitFor();
      assert.match(await last.innerText(), /^An owner of the team.* on Trello · /);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "two of one name there are told apart in the rows, in the question and in what is said after it", async () => {
    const LONG = "mira.lund_of_the_harbour_ferries";
    const { on, page } = await start();
    try {
      const { people } = on.board();
      const [one, other] = people.filter(({ not_here, elsewhere }) => not_here && elsewhere);
      for (const [of, username] of [[one!, "miralund"], [other!, LONG]] as const) {
        of.name = `Mira Lund (${username})`;
        of.elsewhere = [{ ...of.elsewhere![0]!, name: username, shown: "Mira Lund" }];
      }
      // On a phone there is no room for both names on one line.
      await page.setViewportSize({ width: 320, height: 800 });
      await on.open("trello");
      for (const username of ["miralund", LONG]) {
        const of = row(page, `Mira Lund, @${username}`);
        await of.waitFor();
        assert.equal(await of.getByRole("button", { name: `Who Mira Lund (${username}) is` }).count(), 1);
        // It goes on in the next line then, and none of it is cut.
        const { isWhole, lines } = await of.locator(".who-there").evaluate((words) => ({ isWhole: words.scrollWidth <= words.clientWidth + 1, lines: words.clientHeight / parseFloat(getComputedStyle(words).lineHeight) }));
        assert.ok(isWhole && (username !== LONG || lines > 1.5), `${username}: ${lines} lines`);
      }
      await row(page, `Mira Lund, @${LONG}`).getByRole("button").click();
      await page.getByRole("dialog", { name: `Who Mira Lund (${LONG}) is` }).getByRole("option", { name: "pat" }).click();
      await dialog(page).getByRole("heading", { name: `Is Mira Lund (${LONG}) the same person as pat?` }).waitFor();
      await dialog(page).getByText(`Everything Mira Lund (${LONG}) did and is assigned to goes to pat. This cannot be undone.`).waitFor();
      await dialog(page).getByRole("button", { name: "Yes, one person" }).click();
      await its(page).getByText(`Mira Lund (${LONG}) on Trello is pat now.`).waitFor();
    } finally {
      await on.end();
    }
  });

  test("whoever is an owner no more is asked nothing of who somebody is, and goes on at the row", async () => {
    const { on, page } = await start();
    try {
      const isAsked = page.getByRole("heading", { name: "Change who Dana Whitfield on Trello is?" });
      const isAtTheRow = () => until(() => row(page, "Dana Whitfield").evaluate((of) => of === document.activeElement), "the focus is on the row");
      const comesBack = () => page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange")));
      const button = row(page, "Dana Whitfield").getByRole("button");
      const opened: (() => Promise<unknown>)[] = [
        async () => (await button.click(), page.getByRole("dialog", { name: "Who Dana Whitfield is" }).waitFor()),
        async () => (await choose(page, "Dana Whitfield", "pat"), isAsked.waitFor()),
      ];
      for (const opens of opened) {
        on.server.switches.owns = true;
        await on.open("trello");
        await opens();
        on.server.switches.owns = false;
        await comesBack();
        await page.locator("dialog").waitFor({ state: "detached" });
        await button.waitFor({ state: "detached" });
        await isAtTheRow();
      }
      // The yes comes in the very moment: it is refused, which is said over the page.
      on.server.switches.owns = true;
      await on.open("trello");
      await choose(page, "Dana Whitfield", "pat");
      const yes = dialog(page).getByRole("button", { name: "Yes, it is pat" });
      await until(async () => (await yes.getAttribute("aria-disabled")) === "false", "it can be answered");
      on.server.switches.owns = false;
      await yes.click();
      await page.locator(".told").getByText("Only an owner of the team can do that.").waitFor();
      await button.waitFor({ state: "detached" });
      await isAtTheRow();
      assert.match(await row(page, "Dana Whitfield").innerText(), /is dana/);
    } finally {
      await on.end();
    }
  });

  test("a press that only an owner has is refused to whoever is one no more, and they go on at the head of the page", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      const lets = async () => {
        await its(page).getByRole("button", { name: "Let go of it…" }).click();
        await dialog(page).getByRole("button", { name: "Let go of it", exact: true }).waitFor();
        return dialog(page).getByRole("button", { name: "Let go of it", exact: true });
      };
      const by = async (name: string) => its(page).getByRole("button", { name, exact: true });
      const cut = { cut: { is: "added_again" as const, since: ago(30) } };
      for (const [stands, button] of [[{}, () => by("Pause")], [{ paused: { by: on.board().people[0]!.id, since: ago(3) } }, () => by("Go on")], [cut, () => by("Bring it back")], [{}, lets]] as const) {
        Object.assign(switches, { owns: true, stands });
        await on.open("trello");
        const pressed = await button();
        await pressed.waitFor();
        switches.owns = false;
        await pressed.click();
        await page.locator(".told").getByText("Only an owner of the team can do that.").waitFor();
        await pressed.waitFor({ state: "detached" });
        await page.locator("dialog").waitFor({ state: "detached" });
        await until(() => page.getByRole("heading", { name: "Trello", exact: true }).evaluate((of) => of === document.activeElement), "the focus is on the heading");
        assert.equal(await its(page).locator(".acts button").count(), 0);
      }
    } finally {
      await on.end();
    }
  });

  test("whoever lets go of a board while Trello has not answered reads which work item that is of, for as long as it is so", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      const item = [...on.board().held.values()].map(({ whole }) => whole).find((one) => !one.kind && one.state === "open")!;
      switches.stands = { waits_for: item.number };
      await stopsTheClock(page);
      await on.open("trello");
      await its(page).getByRole("button", { name: "Let go of it…" }).click();
      const said = dialog(page).getByText(`Trello has not said yet whether ${item.number} ${item.title} got a card there. Mostly it does within a few minutes. If you let go now, Brigade does not find out any more, and you have to look on Ferry app yourself.`);
      await said.waitFor();
      switches.stands = {};
      await looksAgain(page);
      await said.waitFor({ state: "detached" });
      await dialog(page).getByRole("button", { name: "Let go of it", exact: true }).waitFor();
    } finally {
      await on.end();
    }
  });

  test("whoever is nobody of the team becomes one of them for good, as on the page People", async () => {
    const { on, page } = await start();
    try {
      await on.open("trello");
      await choose(page, "Jonas Beck", "pat");
      await dialog(page).getByRole("heading", { name: "Is Jonas Beck the same person as pat?" }).waitFor();
      await dialog(page).getByText("Everything Jonas Beck did and is assigned to goes to pat. This cannot be undone.").waitFor();
      await dialog(page).getByRole("button", { name: "Yes, one person" }).click();
      await its(page).getByText("Jonas Beck on Trello is pat now.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("Home says what happened last to a work item, and not that a match was put right after it", async () => {
    const { on, page } = await start();
    try {
      const board = on.board();
      const dana = board.people.find(({ name, not_here }) => !not_here && name.startsWith("dana"))!;
      const pat = board.people.find(({ name, not_here }) => !not_here && name.startsWith("pat"))!;
      const one = [...board.held.values()].find(({ whole }) => whole.assignee_id === dana.id && whole.elsewhere)!.whole;
      const at = new Date().toISOString();
      board.took({ items: [{ ...one, title: "Written anew by pat", updated_at: at, history: [...one.history, { at, by: pat.name, by_id: pat.id, what: "retitled" }] }] });
      await on.open("trello");
      await choose(page, "Dana Whitfield", "Not in the team");
      await dialog(page).getByRole("button", { name: "Yes, not in the team" }).click();
      await its(page).getByText("Dana Whitfield on Trello is not in the team now.").waitFor();
      assert.match(board.held.get(one.id)!.whole.history.at(-1)!.what, /^an owner of the team said/);
      await on.open("home");
      const line = page.locator(".changes li").filter({ hasText: "Written anew by pat" });
      await line.getByText("pat retitled").waitFor();
      assert.equal(await page.locator(".changes").getByText("an owner of the team").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("somebody who is two people there is not made one with somebody of the team, and whoever left it keeps a name", async () => {
    const { on, page } = await start();
    try {
      const board = on.board();
      const jonas = board.people.find(({ name }) => name === "Jonas Beck")!;
      board.took({ people: [{ ...jonas, elsewhere: [...jonas.elsewhere!, { tool: "trello", id: "another", name: "jonas-2", shown: "Jonas at home" }] }] });
      const dana = board.people.find(({ name, not_here }) => !not_here && name.startsWith("dana"))!;
      board.go(dana.id);
      await on.open("trello");
      await row(page, "Dana Whitfield").getByText("is dana").waitFor();
      await choose(page, "Jonas at home", "pat");
      await dialog(page).getByRole("heading", { name: "Change who Jonas at home on Trello is?" }).waitFor();
      await dialog(page).getByText(/from Jonas Beck to pat\./).waitFor();
      assert.equal(await dialog(page).getByText("cannot be undone").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("a word that is refused changes nothing, and the page says why", async () => {
    const { on, page } = await start();
    try {
      await on.open("trello");
      const was = await row(page, "Sam Okafor").innerText();
      on.server.switches.refusesWho = true;
      await choose(page, "Sam Okafor", "Not in the team");
      await dialog(page).getByRole("button", { name: "Yes, not in the team" }).click();
      await its(page).getByRole("alert").getByText("This team has as many people as it can.").waitFor();
      assert.equal(await row(page, "Sam Okafor").innerText(), was);
    } finally {
      await on.end();
    }
  });

  test("a colleague reads who is who and changes nothing", async () => {
    const { on, page } = await start(false);
    try {
      await on.open("trello");
      await row(page, "Sam Okafor").getByText("is sam").waitFor();
      assert.equal(await its(page).locator(".who-is-who button").count(), 0);
      assert.equal(await its(page).getByText("On the page People").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("the page People leads the owner to the row", async () => {
    const { on, page } = await start();
    try {
      await on.open("people");
      const way = page.getByRole("link", { name: /on Trello$/ }).first();
      const at = new URL((await way.getAttribute("href"))!, page.url()).hash.slice(1);
      await way.click();
      await until(async () => page.url().endsWith(`#${at}`), "the page Trello is open at them");
      await until(() => page.evaluate((at) => !!document.getElementById(at)?.contains(document.activeElement), at), "their row has the focus");
    } finally {
      await on.end();
    }
  });
});
