// The store on questions and decisions, against the stand-in: what is on the page at once, what a refusal leaves, and what an undo
// takes back.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, test } from "node:test";
import { ask } from "../src/core/ask.ts";
import { byVersion, isDecision, settling } from "../src/core/decisions.ts";
import { wordsOf } from "../src/core/kept.ts";
import { ofProject, ofRequirement } from "../src/core/named.ts";
import { Store, type Notice } from "../src/core/store.ts";
import type { Changes, Comment, DecisionAct, Wait } from "../src/shapes.ts";
import { LANTERN, PEOPLE, requirement, withProjects } from "../standin/made.ts";
import { elsewhere, standIn, TEAMS, type StandIn } from "../standin/server.ts";

let server: StandIn;
let store: Store;
/** Closes what a test has open: a read that is under way when the stand-in goes would be tried again for ever. */
let leave: (() => void) | undefined;
let notices: Notice[];
let id: string;
const real = globalThis.fetch;
const YOU = PEOPLE[0]!;
const OPTIONS = [{ text: "At noon", why: "One rule." }, { text: "At the hour they give", recommended: true as const }, { text: "At midnight" }];

before(async () => {
  server = await standIn({ built: { app: "app-test", files: new Map(), committed: new Map() } });
  globalThis.fetch = (path, options) =>
    real(`${server.address}${String(path)}`, { ...options, headers: { ...options?.headers, Origin: server.address } });
  withProjects(server.boards.get(TEAMS.ours)!);
});
after(async () => {
  globalThis.fetch = real;
  await server.close();
});
const board = () => server.boards.get(TEAMS.ours)!;
beforeEach(async () => {
  Object.assign(server.switches, { refuse: undefined, lose: false, slow: 0, down: false });
  store = new Store(TEAMS.ours);
  notices = [];
  store.onNotice((notice) => notices.push(notice));
  store.load(await ask("board", { team_ref: TEAMS.ours }));
  id = [...board().held.values()].map(({ whole }) => whole).find((one) => one.stands === "lists" && !one.kind && one.comments.length === 0 && !one.waits_on)!.id;
});
afterEach(() => {
  leave?.();
  leave = undefined;
  store.drop();
});

async function until(true_: () => boolean, what: string): Promise<void> {
  const end = Date.now() + 10_000;
  while (!true_()) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 2));
  }
}
const current = async (): Promise<void> => store.take((await ask("changes", { team_ref: TEAMS.ours, after: store.cursor, wait_seconds: 0 })) as Changes);
const answered = () => until(() => store.shown!.unsent === 0, "every act answered");
/** What sam asks on something, in a session, and its version once this tab has it. */
async function asked(more: Partial<Extract<DecisionAct, { do: "add-decision" }>> = {}): Promise<string> {
  const { decision } = elsewhere(board(), { do: "add-decision", in: `items/${id}`, question: "When does a code end?", options: OPTIONS, of: { person_id: YOU.id }, ...more });
  await current();
  leave = store.opened(id);
  await until(() => !!store.shown!.asked?.some(({ version }) => version === decision) && !!byVersion(store.whole(id)?.comments ?? [], decision), "the question read");
  return decision!;
}
const waits = (): Wait[] => store.shown!.byId.get(id)!.waits_on ?? [];
const comments = (): Comment[] => store.whole(id)!.comments;
const there = (): Comment[] => board().held.get(id)!.whole.comments;
const read = (version: string) => byVersion(comments(), version)?.decision.reads;
/** Without what is the clock's, and what only a server has. */
const plain = (all: Comment[]) => all.map(({ at: _, ...one }) => one);
const same = (what: string) => until(() => JSON.stringify(plain(comments())) === JSON.stringify(plain(there())), what);

test("an answer is on the page at once, asks nobody any more, and is the server's after it", async () => {
  const version = await asked();
  assert.deepEqual(waits(), [{ member: YOU.name, member_id: YOU.id, question: version }]);
  const next: Wait[] = [{ member: PEOPLE[1]!.name, member_id: PEOPLE[1]!.id, for: "the hour on the page" }];
  store.act({ do: "answer-decision", id, version, options: [{ text: "At the hour they give", chosen: true, why: "They leave at six." }], next });
  assert.equal(read(version), "answered");
  const answer = settling(byVersion(comments(), version)!.decision, comments())[0]!.decision;
  // What was not chosen is turned down with it, whoever wrote that.
  assert.deepEqual(answer.options, [{ text: "At noon" }, { text: "At the hour they give", recommended: true, chosen: true, why: "They leave at six." }, { text: "At midnight" }]);
  assert.ok(!store.shown!.asked!.some((one) => one.version === version));
  assert.deepEqual(waits().map(({ decision: _, ...wait }) => wait), next);
  await answered();
  await same("the comments as the server has them");
  assert.equal(notices.at(-1)!.kind, "done");
  assert.match(notices.at(-1)!.text, /^Answered the question on \d+$/);
});

test("an answer is taken back by its undo, before the server has answered too, and the question asks again", async () => {
  const version = await asked();
  store.act({ do: "answer-decision", id, version, answer: "At eight.", next: [] });
  const undo = notices.at(-1)!.undo!;
  store.undo(undo);
  assert.equal(read(version), "open");
  await answered();
  await same("the question open there too");
  assert.equal(read(version), "open");
  assert.deepEqual(waits().map(({ question }: any) => question), [version]);
  assert.equal(notices.at(-1)!.undo, undefined, "nothing puts it back");
});

test("an answer that somebody was faster with is refused, and leaves theirs", async () => {
  const version = await asked();
  elsewhere(board(), { do: "answer-decision", in: `items/${id}`, version, options: [{ text: "At noon", chosen: true }] }, PEOPLE[1]!.name);
  store.act({ do: "answer-decision", id, version, answer: "At eight." });
  assert.equal(read(version), "answered");
  await until(() => notices.some(({ kind }) => kind === "refused"), "the refusal");
  const refused = notices.find(({ kind }) => kind === "refused")!;
  assert.match(refused.text, /^Somebody answered this while you wrote/);
  assert.equal(refused.act?.do, "answer-decision");
  assert.equal(there().filter(isDecision).filter(({ decision }) => decision.to === version).length, 1);
});

test("an answer over the one that was read takes its place, and taking it back brings that one back", async () => {
  const version = await asked();
  const first = elsewhere(board(), { do: "answer-decision", in: `items/${id}`, version, options: [{ text: "At noon", chosen: true }] }, PEOPLE[1]!.name).decision!;
  await current();
  await until(() => read(first) === "stands", "their answer");
  store.act({ do: "answer-decision", id, version, over: [first], options: [{ text: "At midnight", chosen: true }] });
  assert.deepEqual([read(version), read(first)], ["answered", "settled"]);
  await answered();
  await same("both as the server has them");
  store.undo(notices.at(-1)!.undo!);
  // At once, and the question asks nobody meanwhile.
  assert.deepEqual([read(version), read(first)], ["answered", "stands"]);
  await answered();
  await same("the first one again");
  assert.equal(read(first), "stands");
  // A decision names what it takes the place of.
  const over = elsewhere(board(), { do: "add-decision", in: `items/${id}`, question: "Once more?", options: [{ text: "At one", chosen: true }], replaces: [{ in: `items/${id}`, version: first }] }, PEOPLE[1]!.name).decision!;
  await current();
  await until(() => read(first) === "replaced", "the decision over it");
  store.act({ do: "take-back-decision", id, version: over });
  assert.deepEqual([read(version), read(first), read(over)], ["answered", "stands", "taken_back"]);
  await answered();
  await same("the answer again");
});

test("one's own question is withdrawn with why, and asks again once that is undone", async () => {
  store.act({ do: "add-decision", id, question: "Is a minute enough?", of: { person_id: PEOPLE[1]!.id } });
  await answered();
  leave = store.opened(id);
  await until(() => !!store.whole(id), "the comments");
  const { version } = comments().filter(isDecision).at(-1)!.decision;
  store.act({ do: "withdraw-decision", id, version, why: "It was measured." });
  assert.equal(read(version), "withdrawn");
  await answered();
  await same("the question withdrawn there");
  store.undo(notices.at(-1)!.undo!);
  assert.equal(read(version), "open");
  assert.match(notices.at(-1)!.text, /^What was written on \d+ is taken back$/);
  await answered();
  await same("the question open there");
});

test("a decision is written down on a project and on a requirement, and taken back", async () => {
  leave = store.opened(ofProject(LANTERN));
  await until(() => !!store.shown!.pages.get(LANTERN), "the project");
  const on = ofRequirement(LANTERN, requirement(3));
  store.openedWhole(on);
  await until(() => !!store.wholeRequirement(on), "the requirement");
  for (const [place, all] of [[ofProject(LANTERN), () => store.shown!.pages.get(LANTERN)!.comments], [on, () => store.wholeRequirement(on)!.comments]] as const) {
    store.act({ do: "add-decision", id: place, question: "Who sees the list?", options: [{ text: "All of us", chosen: true }, { text: "Two people", why: "They are away." }] });
    const last = () => all().filter(isDecision).filter(({ decision }) => decision.question === "Who sees the list?");
    assert.deepEqual(last().map(({ decision }) => [decision.kind, decision.reads, decision.given_by]), [["decision", "stands", YOU.name]]);
    await answered();
    await until(() => /^[0-9a-f]{8}$/.test(last()[0]?.decision.version ?? ""), "the version the server gave it");
    assert.equal(last().length, 1, "it is there once");
    store.act({ do: "take-back-decision", id: place, version: last()[0]!.decision.version });
    assert.equal(last()[0]!.decision.reads, "taken_back");
    await answered();
    await until(() => last()[0]?.decision.reads === "taken_back", "taken back there too");
  }
});

test("what was written of a decision is kept for the next page, with what takes it back", async () => {
  const version = await asked();
  server.switches.slow = 60;
  const kept = () => store.waiting().map(({ act }) => act.do);
  // One option and nothing typed is no text.
  store.act({ do: "answer-decision", id, version, options: [{ text: "At noon", chosen: true }] });
  assert.deepEqual(kept(), []);
  store.act({ do: "add-decision", id, question: "Do we print it?", options: [{ text: "No", chosen: true, why: "It is left about." }, { text: "Small" }], next: [] });
  assert.deepEqual([kept(), store.waiting().flatMap(({ act }) => wordsOf(act))], [["add-decision"], ["Do we print it?", "No", "It is left about.", "Small"]]);
  store.undo(notices.at(-1)!.undo!);
  assert.deepEqual(kept(), ["add-decision", "take-back-decision"]);
  await answered();
  assert.deepEqual(kept(), []);
});
