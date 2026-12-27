// One deed on several work items, in the store against the stand-in: which acts it is, what is told of it, what of it is refused and
// what one undo puts back. And which are chosen, held against what the page shows.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, test } from "node:test";
import { ask } from "../src/core/ask.ts";
import { canBe, Choice, type Deed } from "../src/core/several.ts";
import { Store, type Notice } from "../src/core/store.ts";
import type { Changes, Item } from "../src/shapes.ts";
import { columns, hasEnded, isOff, isWork } from "../src/core/view.ts";
import { LANTERN } from "../standin/made.ts";
import { elsewhere, standIn, TEAMS, type StandIn } from "../standin/server.ts";

let server: StandIn;
let store: Store;
let notices: Notice[];
const real = globalThis.fetch;

before(() => {
  globalThis.fetch = (path, options) => real(`${server.address}${String(path)}`, { ...options, headers: { ...options?.headers, Origin: server.address } });
});
after(() => void (globalThis.fetch = real));
beforeEach(async () => {
  server = await standIn({ built: { app: "app-test", files: new Map(), committed: new Map() } });
  await load();
});
afterEach(async () => {
  store.drop();
  await server.close();
});
async function load(): Promise<void> {
  store = new Store(TEAMS.ours);
  notices = [];
  store.onNotice((notice) => notices.push(notice));
  store.load(await ask("board", { team_ref: TEAMS.ours }));
}

const board = () => server.boards.get(TEAMS.ours)!;
const shown = (id: string) => store.shown!.byId.get(id)!;
const there = (id: string) => board().held.get(id)!.whole;
const some = (count: number, fits: (item: Item) => boolean = () => true): string[] => {
  const all = store.shown!.items.filter((item) => !item.kind && !isOff(item) && item.stands !== "later" && fits(item)).slice(0, count);
  assert.equal(all.length, count, "so many are there");
  return all.map(({ id }) => id);
};
async function until(isSo: () => boolean, what: string): Promise<void> {
  const end = Date.now() + 15_000;
  while (!isSo()) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 2));
  }
}
const answered = () => until(() => store.shown!.unsent === 0, "every act answered");
const texts = () => notices.map(({ kind, several, text }) => [kind, several, text].filter(Boolean).join(": "));
/** What of a work item somebody can say, and so what an undo has to give back. */
const said = ({ list, state, assignee, assignee_id, roadmap, releases, tags, place, urgent }: Item) => ({ list, state, assignee, assignee_id, roadmap, releases, tags, place, urgent });

const DEEDS: [name: string, deed: () => Deed, says: RegExp, isDone: (item: Item) => boolean][] = [
  ["done", () => ({ do: "state", is: "done" }), /^12 work items closed as done\.$/, ({ state }) => state === "done"],
  ["dropped", () => ({ do: "state", is: "dropped" }), /^12 work items closed as dropped\.$/, ({ state }) => state === "dropped"],
  ["later", () => ({ do: "state", is: "later" }), /^12 work items put off\.$/, ({ state }) => state === "later"],
  ["moved", () => ({ do: "move", list: "doing" }), /^12 work items moved to Doing\.$/, ({ list }) => list === "doing"],
  ["assigned", () => ({ do: "assign", to: { person_id: store.shown!.you } }), /^12 work items assigned to .+\.$/, ({ assignee_id }) => assignee_id === store.shown!.you],
  ["urgent", () => ({ do: "urgent", is: true }), /^12 work items marked as urgent\.$/, ({ urgent }) => urgent === true],
  ["put", () => ({ do: "put", roadmap: goal() }), /^12 work items put under \d+ ".+"\.$/, ({ roadmap }) => roadmap === goal()],
];
const goal = () => store.shown!.roadmap[0]!;

for (const [name, deed, says, isDone] of DEEDS) {
  test(`one deed on twelve is there at once, is told of once, and one undo gives all of them back: ${name}`, async () => {
    const ids = some(12, (item) => isWork(item) && !isDone(item));
    const before = ids.map((id) => said(shown(id)));
    let changes = 0;
    store.subscribe(() => changes++);
    store.actOnAll(deed(), ids);
    assert.ok(ids.every((id) => isDone(shown(id))), "all at once");
    assert.equal(changes, 1, "the page is drawn once for it");
    assert.equal(store.shown!.unsent, 12);
    assert.equal(notices.length, 1);
    assert.match(notices[0]!.text, says);
    await answered();
    assert.ok(ids.every((id) => isDone(there(id) as never)), "at the server");
    assert.equal(notices.length, 1, "and nothing more is told");
    store.undo(notices[0]!.undo);
    assert.deepEqual(ids.map((id) => said(shown(id))), before, "back at once");
    assert.equal(notices.at(-1)!.text, "12 put back.");
    await answered();
    assert.deepEqual(ids.map((id) => said(shown(id))), before, "and once the server has answered");
    assert.equal(notices.length, 2);
  });
}

test("an undo that is pressed before the server has answered puts all of them back", async () => {
  const ids = some(20);
  const before = ids.map((id) => said(shown(id)));
  store.actOnAll({ do: "state", is: "dropped" }, ids);
  store.undo();
  assert.deepEqual(ids.map((id) => said(shown(id))), before);
  await answered();
  assert.deepEqual(ids.map((id) => said(shown(id))), before);
  assert.deepEqual(texts(), ["done: 20 work items closed as dropped.", "done: 20 put back."]);
});

test("what has ended already, or is so already, is left out and counted", async () => {
  const [a, b, c, d] = some(4) as [string, string, string, string];
  store.act({ do: "state", id: a, is: "dropped" });
  store.act({ do: "state", id: b, is: "later" });
  notices = [];
  store.actOnAll({ do: "state", is: "done" }, [a, b, c, d]);
  assert.equal(shown(a).state, "dropped", "how it ended is not written over");
  assert.equal(shown(b).state, "done");
  store.actOnAll({ do: "state", is: "later" }, [a, b, c, d]);
  store.actOnAll({ do: "state", is: "open" }, [a, b, c, d]);
  assert.deepEqual(texts(), [
    "done: 3 work items closed as done. 1 had ended already.",
    "done: Nothing was changed. 4 had ended already.",
    "done: 4 work items opened again.",
  ]);
  await answered();
  const [first, ...others] = some(3, ({ list }) => list !== "done");
  store.actOnAll({ do: "move", list: "done" }, [first!]);
  store.actOnAll({ do: "move", list: "done" }, [first!, ...others]);
  assert.deepEqual(texts().slice(-2), ["done: 1 work item moved to Done.", "done: 2 work items moved to Done. 1 was in Done already."]);
  await answered();
});

test("the undo leaves what somebody else has changed since, and says how many", async () => {
  const ids = some(5);
  store.actOnAll({ do: "state", is: "done" }, ids);
  await answered();
  for (const id of ids.slice(0, 2)) elsewhere(board(), { do: "state", id, is: "dropped" });
  store.take((await ask("changes", { team_ref: TEAMS.ours, after: store.cursor, wait_seconds: 0 })) as Changes);
  store.undo();
  assert.equal(notices.at(-1)!.text, "3 put back. 2 were changed since, and stay as they are.");
  await answered();
  assert.deepEqual(ids.map((id) => there(id).state), ["dropped", "dropped", "open", "open", "open"]);
  for (const id of ids) if (there(id).state === "open") elsewhere(board(), { do: "state", id, is: "done" });
});

test("those that the server refuses are told of once, with why, and are chosen again; the undo is for the others", async () => {
  const ids = some(6);
  const gone = ids.slice(1, 3);
  const before = ids.map((id) => said(shown(id)));
  // The board does not have these any more, and this page has not heard of it.
  const held = gone.map((id) => [id, board().held.get(id)!] as const);
  for (const id of gone) board().held.delete(id);
  store.actOnAll({ do: "state", is: "done" }, ids);
  await answered();
  const [first, corrected, refused, ...more] = notices;
  assert.deepEqual(more, []);
  assert.equal(first!.text, "6 work items closed as done.");
  assert.deepEqual([corrected!.text, corrected!.corrects, corrected!.undo], ["4 work items closed as done.", true, first!.undo]);
  assert.deepEqual([refused!.kind, refused!.several], ["refused", "2 of 6 were not closed as done"]);
  assert.equal(refused!.text.split(". ").length, 1, "one reason, said once");
  assert.deepEqual([...store.choice.all()], gone);
  assert.deepEqual(gone.map((id) => shown(id).state), ["open", "open"]);
  for (const [id, one] of held) board().held.set(id, one);
  store.undo();
  assert.equal(notices.at(-1)!.text, "4 put back.");
  await answered();
  assert.deepEqual(ids.map((id) => said(shown(id))), before);
});

test("when all of them are refused nothing is left to undo", async () => {
  const ids = some(3);
  for (const id of ids) board().held.delete(id);
  store.actOnAll({ do: "state", is: "done" }, ids);
  await answered();
  assert.deepEqual(notices.map(({ kind }) => kind), ["done", "refused"]);
  assert.equal(notices[1]!.several, "3 work items were not closed as done");
  store.undo();
  assert.equal(notices.at(-1)!.text, "There is nothing to undo.");
});

test("an undo that the server refuses for some says so once", async () => {
  const ids = some(4);
  store.actOnAll({ do: "state", is: "dropped" }, ids);
  await answered();
  board().held.delete(ids[0]!);
  store.undo();
  await answered();
  assert.deepEqual(texts().slice(1, 2), ["done: 4 put back."]);
  assert.match(texts().at(-1)!, /^not undone: 1 of 4 could not be put back\. /);
  assert.equal(notices.length, 3);
});

test("the planned releases that a drop or a putting off takes away come back with its undo, for one and for several", async () => {
  const history = [{ at: "2026-11-01T08:00:00Z", by: "sam@example.com", what: "created" }];
  board().projects.put({ id: LANTERN, name: "Lantern", requirements: [], releases: [{ id: "next", name: "2.0" }, { id: "out", name: "1.0", published: "2026-12-01" }], comments: [], history });
  const ids = some(3);
  for (const id of ids) there(id).releases = ["out", "next"];
  await load();
  assert.deepEqual(shown(ids[0]!).releases, ["out", "next"]);
  for (const is of ["later", "dropped"] as const) {
    store.act({ do: "state", id: ids[0]!, is });
    assert.deepEqual(shown(ids[0]!).releases, ["out"], "it leaves the one still to come at once");
    await answered();
    assert.deepEqual(there(ids[0]!).releases, ["out"]);
    store.undo();
    await answered();
    assert.deepEqual([there(ids[0]!).state, there(ids[0]!).releases], ["open", ["out", "next"]]);
    store.actOnAll({ do: "state", is }, ids);
    await answered();
    assert.deepEqual(ids.map((id) => there(id).releases), [["out"], ["out"], ["out"]]);
    store.undo();
    assert.equal(notices.at(-1)!.text, "3 put back.");
    await answered();
    assert.deepEqual(ids.map((id) => [there(id).state, there(id).releases]), ids.map(() => ["open", ["out", "next"]]));
  }
  notices = [];
  store.act({ do: "state", id: ids[0]!, is: "dropped" });
  store.undo();
  assert.equal(notices.length, 2, "one message for the one undo");
  assert.match(notices[1]!.text, /open again/);
  store.act({ do: "state", id: ids[0]!, is: "done" });
  assert.deepEqual(shown(ids[0]!).releases, ["out", "next"], "what is done goes out with it");
});

test("what its roadmap item puts off meanwhile is opened again, and it is said that it goes out in no release", async () => {
  const history = [{ at: "2026-11-01T08:00:00Z", by: "sam@example.com", what: "created" }];
  board().projects.put({ id: LANTERN, name: "Lantern", requirements: [], releases: [{ id: "next", name: "2.0" }], comments: [], history });
  const ids = some(3, ({ list }) => list === "todo");
  for (const id of ids) Object.assign(there(id), { releases: ["next"], roadmap: goal() });
  elsewhere(board(), { do: "state", id: goal(), is: "later" });
  await load();
  assert.equal(shown(ids[0]!).stands, "later");
  store.act({ do: "state", id: ids[0]!, is: "dropped" });
  await answered();
  store.undo();
  await answered();
  assert.match(notices.at(-1)!.text, /^Put back: .+\. It is no longer to go out in .*2\.0.*, because what is put off goes out in no release\.$/);
  store.actOnAll({ do: "state", is: "dropped" }, ids);
  await answered();
  store.undo();
  await answered();
  assert.equal(there(ids[1]!).state, "open");
  assert.match(notices.at(-1)!.text, /^3 put back\. 2 of them are no longer to go out in the releases to come, /);
  assert.ok(notices.every(({ kind }) => kind === "done"), "and nothing was refused");
});

test("an undo says how many stay as they are, whatever the reason", async () => {
  const [first, second] = store.shown!.roadmap as [string, string];
  const ids = some(4, ({ roadmap }) => roadmap !== second);
  ids.slice(0, 2).forEach((id) => (there(id).roadmap = first));
  ids.slice(2).forEach((id) => delete there(id).roadmap);
  await load();
  store.actOnAll({ do: "put", roadmap: second }, ids);
  await answered();
  store.act({ do: "state", id: first, is: "done" });
  await answered();
  store.undo(notices[0]!.undo);
  assert.match(notices.at(-1)!.text, /^2 put back\. 2 stay as they are\. It was under .+ closed/);
  await answered();
});

test("what was taken back before the server refused it is not told of as refused, nor chosen", async () => {
  const ids = some(4);
  board().held.delete(ids[1]!);
  store.actOnAll({ do: "state", is: "done" }, ids);
  store.undo();
  await answered();
  assert.deepEqual(texts(), ["done: 4 work items closed as done.", "done: 4 put back."]);
  assert.equal(store.choice.all().size, 0);
});

test("what a release carried is closed with the others, as it is by itself, and is not said to be opened again", async () => {
  const [id] = some(1) as [string];
  Object.assign(there(id), { list: "done", list_name: "Done", shipped: true, stands: "done" });
  await load();
  assert.deepEqual(canBe([shown(id)]), { closed: true, opened: false });
  store.actOnAll({ do: "state", is: "open" }, [id]);
  assert.equal(notices.at(-1)!.text, "Nothing was changed. 1 was open already.");
  store.actOnAll({ do: "state", is: "done" }, [id]);
  await answered();
  assert.equal(there(id).state, "done");
});

test("a work item that this tab has just added is one of them, and is put back under the name it got", async () => {
  const id = store.act({ do: "add", title: "One more" })!;
  store.actOnAll({ do: "state", is: "done" }, [id, ...some(1)]);
  await answered();
  assert.equal(there(store.now(id)).state, "done");
  store.undo(notices.at(-1)!.undo);
  await answered();
  assert.equal(there(store.now(id)).state, "open");
});

test("what is refused with a work item that was not added is heard of, and the others are told of", async () => {
  server.switches.refuse = { code: "conflict", message: "The board is full.", reason: "board_full" } as never;
  const id = store.act({ do: "add", title: "One more" })!;
  const [other] = some(1, ({ id: is }) => is !== id);
  store.actOnAll({ do: "state", is: "done" }, [id, other!]);
  await until(() => notices.some(({ several }) => !!several), "the refusal of the deed");
  await answered();
  assert.match(texts().at(-1)!, /^refused: .*not closed as done: /);
});

// Which are chosen

const all = (view = {}) => columns(store.shown!, view);
const chosen = (view = {}) => store.choice.among(all(view)).map(({ id }) => id);
const listed = (key: string, view = {}) => all(view).find(({ list }) => list.key === key)!.items;

test("a run goes from the last one chosen to this one, and a shorter one lets go only of its own", () => {
  const items = listed("todo").map(({ id }) => id);
  const { choice } = store;
  choice.turn(items[8]!);
  choice.turn(items[2]!);
  choice.runTo(items[5]!, all());
  assert.deepEqual(chosen(), [2, 3, 4, 5, 8].map((at) => items[at]));
  choice.runTo(items[3]!, all());
  assert.deepEqual(chosen(), [2, 3, 8].map((at) => items[at]));
  choice.runTo(items[0]!, all());
  assert.deepEqual(chosen(), [0, 1, 2, 8].map((at) => items[at]));
  // In another list it begins anew there and lets go of nothing.
  const other = listed("doing").map(({ id }) => id);
  choice.runTo(other[1]!, all());
  choice.runTo(other[2]!, all());
  assert.deepEqual(new Set(chosen()), new Set([0, 1, 2, 8].map((at) => items[at]).concat([other[1], other[2]])));
});

test("a run by key begins at the card with the focus, and goes on from where it ended", () => {
  const items = listed("todo").map(({ id }) => id);
  const { choice } = store;
  choice.runTo(items[4]!, all(), items[3]);
  choice.runTo(items[5]!, all(), items[4]);
  assert.deepEqual(chosen(), items.slice(3, 6));
  choice.runTo(items[4]!, all(), items[5]);
  assert.deepEqual(chosen(), items.slice(3, 5));
  choice.runTo(items[9]!, all(), items[8]);
  assert.deepEqual(chosen(), [3, 4, 8, 9].map((at) => items[at]));
});

test("all of a list is all that the filters leave of it, and what they take away is let go for good", () => {
  const { choice } = store;
  const tag = listed("todo").find(({ tags }) => tags.length > 0)!.tags[0]!;
  const some = listed("todo", { tag: [tag] });
  assert.ok(some.length > 0 && some.length < listed("todo").length);
  choice.turnAll(some);
  assert.equal(chosen().length, some.length);
  choice.turnAll(listed("todo"));
  assert.equal(chosen().length, listed("todo").length);
  assert.equal(chosen({ tag: [tag] }).length, some.length, "the number is right before anything is let go");
  choice.settle(all({ tag: [tag] }));
  assert.equal(chosen().length, some.length);
  choice.turnAll(some);
  assert.equal(chosen().length, 0);
});

test("one that somebody else closes is let go, and does not come back with a second change", () => {
  const { choice } = store;
  const [a, b] = listed("todo");
  choice.turn(a!.id);
  choice.turn(b!.id);
  store.act({ do: "state", id: a!.id, is: "done" });
  assert.ok(hasEnded(shown(a!.id)));
  assert.deepEqual(chosen(), [b!.id]);
  choice.settle(all());
  store.act({ do: "state", id: a!.id, is: "open" });
  assert.deepEqual(chosen(), [b!.id]);
});

test("a run that goes on after a filter does not bring back what that took away", () => {
  const { choice } = store;
  const [x] = listed("doing");
  const items = listed("todo");
  choice.turn(x!.id);
  choice.turn(items[2]!.id);
  choice.settle(all().filter(({ list }) => list.key === "todo"));
  assert.deepEqual(chosen(), [items[2]!.id]);
  choice.runTo(items[3]!.id, all());
  assert.deepEqual(chosen(), [items[2]!.id, items[3]!.id]);
});

test("what was refused is not added to what somebody has chosen since", () => {
  const choice = new Choice((id) => id);
  choice.turn("a");
  choice.again(["b", "c"]);
  assert.deepEqual([...choice.all()], ["a"]);
});
