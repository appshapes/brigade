// The store against the stand-in: what is on the page at once, what is taken back, and what an undo puts back.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, test } from "node:test";
import { ask } from "../src/core/ask.ts";
import { Store, type Notice } from "../src/core/store.ts";
import type { Act } from "../src/core/acts.ts";
import type { Changes, Item, List } from "../src/shapes.ts";
import { columns, countsOf, hasEnded, inWords, isLost, onBoard, reordered, roadmapOf, seenIn, tally, waitsOf, withWait, type Many, type View } from "../src/core/view.ts";
import { dice } from "../standin/made.ts";
import { elsewhere, standIn, TEAMS, type StandIn } from "../standin/server.ts";

let server: StandIn;
let store: Store;
let notices: Notice[];
const real = globalThis.fetch;

before(async () => {
  server = await standIn({ built: { app: "app-test", files: new Map(), committed: new Map() } });
  // What a browser adds by itself: the page's address before the path, and its origin.
  globalThis.fetch = (path, options) =>
    real(`${server.address}${String(path)}`, { ...options, headers: { ...options?.headers, Origin: server.address } });
});
after(async () => {
  globalThis.fetch = real;
  await server.close();
});
beforeEach(async () => {
  Object.assign(server.switches, { refuse: undefined, lose: false, slow: 0, down: false });
  store = new Store(TEAMS.ours);
  notices = [];
  store.onNotice((notice) => notices.push(notice));
  store.load(await ask("board", { team_ref: TEAMS.ours }));
});

// One that failed half way sends nothing more, which would keep the tests from ending.
afterEach(() => store.drop());

const board = () => server.boards.get(TEAMS.ours)!;
const shown = (id: string) => store.shown!.byId.get(id)!;
const there = (id: string) => board().held.get(id)!.whole;
const some = (fits: (item: Item) => boolean) => store.shown!.items.find((item) => !item.kind && !hasEnded(item) && item.stands !== "later" && fits(item))!;
const refused = () => notices.filter(({ kind }) => kind !== "done");
async function until(true_: () => boolean, what: string): Promise<void> {
  const end = Date.now() + 15_000;
  while (!true_()) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 2));
  }
}
const answered = () => until(() => store.shown!.unsent === 0, "every act answered");
async function current(): Promise<void> {
  const answer = await ask("changes", { team_ref: TEAMS.ours, after: store.cursor, wait_seconds: 0 });
  store.take(answer as Changes);
}

test("a server from before it was told who is gone says nothing of them, and nobody is", async () => {
  const { gone: _, ...before } = await ask("board", { team_ref: TEAMS.ours });
  store.load(before as Parameters<Store["load"]>[0]);
  assert.deepEqual(store.shown!.gone, []);
});

test("an act is on the page at once, and at the server after it", async () => {
  const { id } = some(({ list }) => list === "todo");
  store.act({ do: "move", id, list: "done" });
  assert.equal(shown(id).list, "done");
  assert.equal(there(id).list, "todo");
  await answered();
  assert.equal(there(id).list, "done");
  assert.equal(shown(id).list, "done");
});

test("whoever comments has answered at once, and still has once the server says so", async () => {
  const { id } = some(({ answered_by }) => answered_by !== store.shown!.you);
  store.act({ do: "comment", id, text: "Yes." });
  assert.equal(shown(id).answered_by, store.shown!.you);
  await answered();
  await current();
  assert.equal(shown(id).answered_by, store.shown!.you);
});

test("a refused act is taken back, and says why", async () => {
  const { id } = some(({ list }) => list === "todo");
  server.switches.refuse = { code: "conflict", message: "The board is full.", retryable: false, details: { reason: "board_full" } };
  store.act({ do: "move", id, list: "done" });
  assert.equal(shown(id).list, "done");
  await until(() => refused().length > 0, "a refusal");
  assert.equal(shown(id).list, "todo");
  assert.equal(refused()[0]!.text, "The board is full.");
});

test("an act whose answer is lost is done once", async () => {
  const { id, comments } = some(() => true);
  server.switches.lose = true;
  store.act({ do: "comment", id, text: "Once." });
  await answered();
  assert.equal(there(id).comments.filter(({ text }) => text === "Once.").length, 1);
  assert.equal(shown(id).comments, comments + 1);
});

test("a new work item is there once, whichever answer comes first", async () => {
  server.switches.slow = 150;
  store.act({ do: "add", title: "A new one", list: "todo" });
  const named = () => store.shown!.items.filter(({ title }) => title === "A new one");
  assert.equal(named().length, 1);
  const { id } = named()[0]!;
  // An act on it goes with it, by the id it gets.
  store.act({ do: "tag", id, add: ["web"], remove: [] });
  await until(() => [...board().held.values()].some(({ whole }) => whole.title === "A new one"), "it is at the server");
  await current();
  assert.equal(named().length, 1);
  await answered();
  await current();
  assert.equal(named().length, 1);
  assert.deepEqual(named()[0]!.tags, ["web"]);
  assert.deepEqual(there(store.now(id)).tags, ["web"]);
});

test("an answer that arrives late does not put an older state over a newer one", async () => {
  const { id } = some(({ list }) => list === "todo");
  elsewhere(board(), { do: "move", id, list: "doing" });
  const late = (await ask("changes", { team_ref: TEAMS.ours, after: store.cursor, wait_seconds: 0 })) as Changes;
  store.act({ do: "move", id, list: "review" });
  await answered();
  store.take(late);
  assert.equal(shown(id).list, "review");
});

test("a server that is another version says so, though it has the same app and nothing on the board changed", async () => {
  const had = store.shown!;
  let heard = 0;
  store.subscribe(() => heard++);
  await current();
  assert.equal(store.shown, had);
  server.switches.version = "0.75.0";
  await current();
  assert.equal(store.shown!.version, "0.75.0");
  assert.equal(heard, 1);
  server.switches.version = "0.74.0";
});

test("a text that somebody else changed is not written over, and both are known", async () => {
  const { id, title } = some(() => true);
  elsewhere(board(), { do: "edit", id, title: { was: title, is: "Theirs" } });
  store.act({ do: "edit", id, title: { was: title, is: "Mine" } });
  await until(() => refused().length > 0, "a refusal");
  assert.equal(there(id).title, "Theirs");
  assert.deepEqual(refused()[0]!.conflict, { do: "edit", id, title: { was: title, is: "Mine" } });
});

test("what is written stays on the page until the work item read again has it", async () => {
  const { id } = some(({ comments }) => comments > 0);
  const close = store.opened(id);
  await until(() => store.whole(id) !== undefined, "the work item");
  const had = store.whole(id)!;
  let lost = false;
  const watch = store.subscribe(() => {
    const whole = store.whole(id)!;
    lost ||= whole.description !== "Another." || whole.comments.at(-1)!.text !== "Said.";
  });
  store.act({ do: "comment", id, text: "Said." });
  lost = false;
  store.act({ do: "edit", id, description: { was: had.description ?? "", is: "Another." } });
  await answered();
  await until(() => (store.whole(id)?.history.at(-1)?.what ?? "") === "description changed", "the work item read again");
  assert.equal(lost, false);
  assert.equal(store.whole(id)!.comments.length, had.comments.length + 1);
  watch();
  close();
});

const undone: [string, (item: Item) => Act][] = [
  ["move", ({ id }) => ({ do: "move", id, list: "review" })],
  ["assign", ({ id }) => ({ do: "assign", id, to: null })],
  ["tag", ({ id, tags }) => ({ do: "tag", id, add: ["one more", ...tags.slice(-1)], remove: [] })],
  ["urgent", ({ id }) => ({ do: "urgent", id, is: true })],
  ["edit", ({ id, title }) => ({ do: "edit", id, title: { was: title, is: "Other words" } })],
  ["done", ({ id }) => ({ do: "state", id, is: "done" })],
  ["dropped", ({ id }) => ({ do: "state", id, is: "dropped" })],
  ["put off", ({ id }) => ({ do: "state", id, is: "later" })],
  ["waits", ({ id }) => ({ do: "waits", id, on: [{ item: some((item) => item.id !== id).id }] })],
  ["put", ({ id }) => ({ do: "put", id, roadmap: null })],
];
for (const [name, make] of undone) {
  test(`an undo puts back: ${name}`, async () => {
    const was = some(({ list, assignee_id, roadmap }) => list === "todo" && !!assignee_id && !!roadmap);
    store.act(make(was));
    await answered();
    store.undo();
    await answered();
    const { updated_at: _, ...is } = shown(was.id);
    const { updated_at: __, ...had } = was;
    assert.deepEqual(is, had);
    assert.deepEqual(refused(), []);
  });
}

test("an undo leaves what somebody else has changed since", async () => {
  const { id } = some(({ list }) => list === "todo");
  store.act({ do: "move", id, list: "doing" });
  await answered();
  elsewhere(board(), { do: "move", id, list: "review" });
  await current();
  store.undo();
  assert.match(refused()[0]!.text, /changed that since/);
  assert.equal(there(id).list, "review");
});

test("an undo of how it stands, or of what it waits on, leaves what a colleague has said since", async () => {
  const [{ id }, other] = [some((item) => item.list === "todo" && !item.waits_on), some(({ list }) => list === "doing")];
  store.act({ do: "state", id, is: "later" });
  await answered();
  elsewhere(board(), { do: "state", id, is: "dropped" });
  await current();
  store.undo();
  await answered();
  assert.deepEqual([there(id).state, refused().length], ["dropped", 1]);
  elsewhere(board(), { do: "state", id, is: "open" });
  await current();
  store.act({ do: "waits", id, on: [{ item: other.id }] });
  await answered();
  const theirs = { member: "pat", member_id: "00000000000000c2", for: "the key" };
  elsewhere(board(), { do: "waits", id, on: [theirs] });
  await current();
  store.undo();
  await answered();
  assert.deepEqual([there(id).waits_on, refused().length], [[theirs], 2]);
  assert.match(refused()[1]!.text, /changed that since/);
});

test("a wait on a work item that the server has not named yet is kept with the name it gets", async () => {
  server.switches.slow = 40;
  const { id } = some((item) => item.list === "todo" && !item.waits_on);
  store.act({ do: "add", title: "Just now", list: "todo" });
  const newest = listed("todo").at(-1)!;
  assert.match(newest, /^new-/);
  store.act({ do: "waits", id, on: [{ item: newest }] });
  assert.equal(waitsOf(store.shown!, shown(id)).length, 1);
  await answered();
  assert.deepEqual(there(id).waits_on, [{ item: store.now(newest) }]);
  assert.equal(there(store.now(newest)).title, "Just now");
  assert.deepEqual(refused(), []);
});

test("a roadmap item goes to a place among those it is seen with, and what is not among them keeps its own", () => {
  const order = (id: string, others: string[], place: number) => reordered(["a", "b", "x", "c", "y"], id, others, place).join();
  assert.equal(order("a", ["b", "c"], 1), "b,x,a,c,y");
  assert.equal(order("a", ["b", "c"], 2), "b,x,c,a,y");
  assert.equal(order("c", ["a", "b"], 0), "c,a,b,x,y");
});

test("where a roadmap item stands follows from the work under it", () => {
  const lists: List[] = [{ key: "someday", name: "Someday", hidden: true }, { key: "todo", name: "Todo" }, { key: "doing", name: "Doing" }, { key: "review", name: "Review" }, { key: "done", name: "Done" }];
  const work: Record<string, [stands: Item["stands"], list: string][]> = {
    "nothing under it": [],
    "all still to do": [["lists", "todo"], ["done", "done"]],
    "in Doing": [["lists", "todo"], ["lists", "doing"]],
    "in review": [["lists", "review"], ["later", "someday"]],
    "in Doing, but put off": [["later", "doing"], ["lists", "todo"]],
    "all done": [["done", "done"], ["done", "doing"]],
    "all dropped": [["dropped", "todo"]],
    "nothing done, the rest put off": [["dropped", "todo"], ["later", "todo"]],
    "put off": [["later", "todo"], ["lists", "doing"]],
    "over": [["done", "done"]],
  };
  const items = Object.entries(work).flatMap(([goal, under]) => [
    { id: goal, kind: "roadmap", list: "todo", stands: goal === "put off" ? "later" : goal === "over" ? "done" : "lists" } as Item,
    ...under.map(([stands, list], nth) => ({ id: `${goal} ${nth}`, roadmap: goal, stands, list }) as Item),
  ]);
  const { parts, under } = roadmapOf({ items, byId: new Map(items.map((item) => [item.id, item])), roadmap: Object.keys(work), lists, finished_list: "done" });
  assert.deepEqual(Object.fromEntries(Object.entries(parts).map(([part, some]) => [part, some.map(({ id }) => id)])), {
    settle: ["all done", "all dropped", "nothing done, the rest put off"],
    now: ["in Doing", "in review"],
    next: ["nothing under it", "all still to do", "in Doing, but put off"],
    later: ["put off"],
  });
  assert.equal(under.get("in Doing")!.length, 2);
});

test("the number beside each value of a filter is what the board has once it is chosen, or has more", () => {
  const all = store.shown!;
  const has = (view: View) => onBoard(all, view).length;
  const views: View[] = [{}, { tag: ["web"] }, { hidden: true }, { state: "all" }, { state: "later" }, { state: "ended" }, { list: ["later"] }, { words: "the", roadmap: ["none"] }, { assignee: [all.you, "nobody"] }];
  let held = 0;
  for (const view of views) {
    for (const by of ["list", "assignee", "tag", "roadmap"] as Many[]) {
      const { [by]: chosen = [], ...rest } = view;
      for (const [key, count] of tally(all, view, by)) {
        if (chosen.includes(key)) assert.equal(count, has({ ...rest, [by]: [key] }), `${JSON.stringify(view)} has ${by} ${key}`);
        else assert.equal(count, has({ ...rest, [by]: [...chosen, key] }) - (chosen.length > 0 ? has(view) : 0), `${JSON.stringify(view)} with ${by} ${key}`);
        held += 1;
      }
    }
  }
  assert.ok(held > 200, String(held));
});

test("an undo says that the list it came from is gone, and shows nothing as put back", async () => {
  const { id } = some(({ list }) => list === "ideas");
  store.act({ do: "move", id, list: "todo" });
  await answered();
  store.undo();
  assert.match(refused()[0]!.text, /came from the list Ideas, which the board does not have any more/);
  assert.equal(shown(id).list, "todo");
});

test("an undo of dropping a hidden list brings it back hidden", async () => {
  const was = store.shown!.lists;
  assert.ok(was.some(({ key, hidden }) => key === "later" && hidden));
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: ["todo", "doing", "review", "done"], drop: ["later"] });
  await answered();
  assert.deepEqual([refused(), board().lists.map(({ key }) => key)], [[], ["todo", "doing", "review", "done"]]);
  store.undo();
  assert.deepEqual(store.shown!.lists, was);
  await answered();
  assert.deepEqual(board().lists, was);
});

test("an undo of bringing a list back takes no work off the board that was opened again in it since", async () => {
  const was = board().lists.map(({ key }) => key);
  const { id } = some(({ list }) => list === "todo");
  elsewhere(board(), { do: "lists", was, lists: [...was, "Once"] });
  elsewhere(board(), { do: "move", id, list: "once" });
  elsewhere(board(), { do: "state", id, is: "done" });
  elsewhere(board(), { do: "lists", was: [...was, "once"], lists: was });
  await current();
  store.act({ do: "lists", was, lists: [...was, "once"] });
  await answered();
  elsewhere(board(), { do: "state", id, is: "open" });
  await current();
  store.undo();
  await until(() => refused().length > 0, "a refusal");
  assert.match(refused()[0]!.text, /Once holds 1 work item/);
  assert.equal(board().lists.at(-1)!.key, "once");
  elsewhere(board(), { do: "move", id, list: "todo" });
  elsewhere(board(), { do: "lists", was: [...was, "once"], lists: was });
});

test("an undo gives back how it stood: what was done is done again, and what a move took up is put off again", async () => {
  const { id, list } = some((item) => item.list === "todo");
  const is = async (state: Item["state"]) => {
    await answered();
    assert.deepEqual([shown(id).state, board().held.get(id)!.whole.state], [state, state]);
  };
  store.act({ do: "state", id, is: "done" });
  store.act({ do: "state", id, is: "open" });
  await is("open");
  store.undo();
  await is("done");
  store.act({ do: "state", id, is: "later" });
  store.act({ do: "move", id, list: "doing" });
  await is("open");
  store.undo();
  await until(() => shown(id).state === "later", "it put off again");
  await is("later");
  assert.equal(shown(id).list, list);
  // Its place is no work: who gives it one leaves it put off.
  store.act({ do: "move", id, list, place: "top" });
  await is("later");
  store.act({ do: "state", id, is: "dropped" });
  store.undo();
  await is("later");
  // Dropped and opened again: it was dropped, and not done.
  store.act({ do: "state", id, is: "dropped" });
  store.act({ do: "state", id, is: "open" });
  await is("open");
  store.undo();
  await is("dropped");
});

test("what ended with nobody saying how is offered no way back to that", async () => {
  const { id } = [...store.shown!.byId.values()].find((item) => item.state === "ended" && !item.kind)!;
  for (const is of ["done", "open"] as const) {
    store.act({ do: "state", id, is });
    assert.equal(!!notices.at(-1)!.undo, is === "open", is);
  }
  await answered();
});

test("an undo of a move keeps what a colleague has said of it since", async () => {
  const { id, list } = some((item) => item.list === "todo");
  const is = async (state: Item["state"], where: string) => {
    await answered();
    const at = there(id);
    assert.deepEqual([shown(id).state, shown(id).list, at.state, at.list], [state, where, state, where]);
  };
  // Put off, given a place in its list, and taken up by somebody else: it stays taken up.
  store.act({ do: "state", id, is: "later" });
  store.act({ do: "move", id, list, place: "top" });
  await answered();
  elsewhere(board(), { do: "state", id, is: "open" });
  await current();
  store.undo();
  await is("open", list);
  // Moved, and put off by somebody else: it goes back, and stays put off.
  store.act({ do: "move", id, list: "doing" });
  await answered();
  elsewhere(board(), { do: "state", id, is: "later" });
  await current();
  store.undo();
  await is("later", list);
  elsewhere(board(), { do: "state", id, is: "open" });
});

test("what is taken up under a roadmap item that is put off stays put off at once, and that is said", async () => {
  const { id, roadmap } = some((item) => !!item.roadmap && item.list === "todo" && !hasEnded(shown(item.roadmap)));
  store.act({ do: "state", id: roadmap!, is: "later" });
  store.act({ do: "state", id, is: "later" });
  await answered();
  await current();
  server.switches.slow = 50;
  store.act({ do: "state", id, is: "open" });
  assert.equal(shown(id).stands, "later");
  assert.match(notices.at(-1)!.text, new RegExp(`taken up again, but stays put off with ${shown(roadmap!).number} `));
  store.act({ do: "move", id, list: "doing" });
  assert.equal(shown(id).stands, "lists", "work under way is not put off");
  store.act({ do: "move", id, list: "todo" });
  assert.equal(shown(id).stands, "later");
  assert.match(notices.at(-1)!.text, /and is now put off with/);
  store.act({ do: "put", id, roadmap: null });
  assert.equal(shown(id).stands, "lists");
  await answered();
  assert.equal(there(id).stands, "lists");
  store.act({ do: "put", id, roadmap: roadmap! });
  store.act({ do: "state", id: roadmap!, is: "open" });
  await answered();
  await current();
});

test("one wait more keeps what is written of the others, and what is over goes only where there is no room", () => {
  const items = Array.from({ length: 14 }, (_, at) => ({ ...some(() => true), id: `n${at}`, stands: at === 1 ? "done" : "lists" }) as Item);
  const byId = new Map(items.map((item) => [item.id, item]));
  const has = (to: number) => ({ ...items[0]!, waits_on: items.slice(1, to + 1).map(({ id }) => ({ item: id })) });
  const more = (to: number) => withWait({ byId, limits: { ...store.shown!.limits, waits: 12 } }, has(to), { item: "n13" }).map((wait) => "item" in wait && wait.item);
  assert.deepEqual(more(2), ["n1", "n2", "n13"]);
  assert.deepEqual([more(12).length, more(12)[0]], [12, "n2"]);
});

test("a wait is told of by what still holds", async () => {
  const { id } = some((item) => !item.waits_on && item.list === "todo");
  const done = some((item) => item.id !== id && item.list === "doing" && !item.waits_on);
  store.act({ do: "state", id: done.id, is: "done" });
  const pat = { member: "pat", member_id: "00000000000000c2" };
  store.act({ do: "waits", id, on: [{ item: done.id }, { ...pat, for: "a price" }, { ...pat, for: "a date" }] });
  assert.match(notices.at(-1)!.text, /waits on pat$/);
  store.act({ do: "waits", id, on: [{ item: done.id }] });
  assert.match(notices.at(-1)!.text, /waits on nothing now$/);
  await answered();
});

test("an undo of a wait knows it by the words the board made of it", async () => {
  const { id } = some((item) => !item.waits_on);
  store.act({ do: "waits", id, on: [{ member: "pat", member_id: "00000000000000c2", for: "the cafe\u0301  on   the corner" }] });
  await answered();
  assert.equal(shown(id).waits_on!.length, 1);
  store.undo();
  await answered();
  assert.deepEqual([shown(id).waits_on, refused()], [undefined, []]);
});

test("how something ended that nobody had said cannot be put back, and is said", async () => {
  const { id } = some(() => true);
  Object.assign(board().held.get(id)!.whole, { state: "ended" });
  elsewhere(board(), { do: "comment", id, text: "Closed long ago" });
  await current();
  await until(() => shown(id).state === "ended", "it ended");
  store.act({ do: "state", id, is: "open" });
  await answered();
  store.undo();
  assert.equal(shown(id).state, "open");
});

test("a list that is hidden or finished says how what moves there stands, before the server does", async () => {
  const { id } = some((item) => item.list === "todo");
  server.switches.slow = 100;
  const stands = (list: string) => (store.act({ do: "move", id, list }), shown(id).stands);
  assert.deepEqual([stands("later"), stands("done"), stands("doing")], ["later", "done", "lists"]);
  await answered();
  assert.equal(shown(id).stands, "lists");
});

test("a roadmap item that is put off puts off what is under it and not under way", async () => {
  const { roadmap } = some((item) => !!item.roadmap && item.list === "todo" && !hasEnded(shown(item.roadmap)));
  const under = (list: string) => store.shown!.items.filter((item) => item.roadmap === roadmap && item.list === list && !hasEnded(item));
  store.act({ do: "state", id: roadmap!, is: "later" });
  await answered();
  await current();
  await until(() => under("todo").every(({ stands }) => stands === "later"), "those that nobody began");
  assert.ok(under("doing").every(({ stands }) => stands === "lists"));
  assert.ok(store.shown!.roadmap.includes(roadmap!), "it keeps its place");
  store.undo();
  await answered();
});

test("what it waits on: over once that is done, asked about once it is dropped, and never itself", async () => {
  const { id } = some((item) => item.list === "todo" && !item.waits_on);
  const on = some((item) => item.list === "doing");
  store.act({ do: "waits", id, on: [{ item: on.id }] });
  await answered();
  const waits = () => waitsOf(store.shown!, shown(id));
  assert.deepEqual([waits().length, waits().some((wait) => isLost(store.shown!, wait))], [1, false]);
  store.act({ do: "state", id: on.id, is: "dropped" });
  assert.deepEqual([waits().length, waits().some((wait) => isLost(store.shown!, wait))], [1, true]);
  store.act({ do: "state", id: on.id, is: "done" });
  assert.equal(waits().length, 0);
  // What ended with nobody saying how may never come either.
  assert.ok(isLost({ byId: new Map([[on.id, { ...shown(on.id), stands: "ended" }]]) }, { item: on.id }));
  await answered();
  store.act({ do: "waits", id: on.id, on: [{ item: id }] });
  await until(() => refused().length === 1, "a refusal");
  assert.match(refused()[0]!.text, /wait on each other/);
  assert.equal(shown(on.id).waits_on, undefined);
});

test("the counts are words, and what counts none is left out but for the two", () => {
  assert.equal(inWords(countsOf([])), "0 done, 0 on the lists");
  const all = (["done", "done", "dropped", "later", "ended", "lists"] as const).map((stands) => ({ stands }));
  assert.equal(inWords(countsOf(all)), "2 done, 1 dropped, 1 later, 1 ended, not said how, 1 on the lists");
});

test("an undo says that the roadmap item it was under is closed", async () => {
  const { id, roadmap } = some((item) => !!item.roadmap && !hasEnded(shown(item.roadmap)));
  store.act({ do: "put", id, roadmap: null });
  await answered();
  elsewhere(board(), { do: "state", id: roadmap!, is: "done" });
  await current();
  store.undo();
  assert.match(refused()[0]!.text, /which is closed\. Reopen that roadmap item first/);
  assert.equal(shown(id).roadmap, undefined);
});

test("an undo that the server refuses is not shown as done", async () => {
  const { id } = some(({ list }) => list === "todo");
  store.act({ do: "move", id, list: "doing" });
  await answered();
  server.switches.refuse = { code: "invalid_input", message: "That cannot be.", retryable: false };
  store.undo();
  await until(() => refused().length > 0, "a refusal");
  assert.equal(refused()[0]!.text, "This could not be put back. That cannot be.");
  assert.equal(shown(id).list, "doing");
});

test("an undo of an edit that somebody has changed since asks nobody to choose", async () => {
  const { id, title } = some(() => true);
  store.act({ do: "edit", id, title: { was: title, is: "Mine once" } });
  await answered();
  elsewhere(board(), { do: "edit", id, title: { was: "Mine once", is: "Theirs since" } });
  store.undo();
  await until(() => refused().length > 0, "a refusal");
  assert.equal(refused()[0]!.conflict, undefined);
  assert.match(refused()[0]!.text, /^This could not be put back\./);
  assert.equal(there(id).title, "Theirs since");
});

test("a list that the server has not answered for can be used at once", async () => {
  const keys = () => store.shown!.lists.map(({ key }) => key);
  const { id } = some(({ list }) => list === "todo");
  server.switches.slow = 50;
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: [...keys(), "Blocked"] });
  const made = keys().at(-1)!;
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: [made, ...keys().slice(0, -1), "Waiting"] });
  store.act({ do: "move", id, list: made });
  store.act({ do: "rename-list", list: made, name: "Stuck" });
  assert.equal(shown(id).list, made);
  assert.equal(store.shown!.lists[0]!.name, "Stuck");
  await answered();
  assert.deepEqual(refused(), []);
  const { key, name } = board().lists[0]!;
  assert.deepEqual([name, board().lists.at(-1)!.name, there(id).list], ["Stuck", "Waiting", key]);
  assert.deepEqual(store.shown!.lists, board().lists);
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: ["todo", "doing", "review", "done"], drop: [key, "later"] });
  await answered();
  assert.deepEqual(refused(), []);
});

test("a list that was refused is not made by what was done after it", async () => {
  const lists = structuredClone(board().lists);
  const keys = () => store.shown!.lists.map(({ key }) => key);
  server.switches.slow = 50;
  server.switches.refuse = { code: "invalid_input", message: "That is no name.", retryable: false };
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: [...keys(), "Parked"] });
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: keys().toReversed() });
  await answered();
  assert.deepEqual(board().lists, lists.toReversed());
  assert.deepEqual(store.shown!.lists, board().lists);
});

test("what was written on a new work item is told of when that is refused", async () => {
  server.switches.slow = 50;
  server.switches.refuse = { code: "invalid_input", message: "The board is full.", retryable: false };
  store.act({ do: "add", title: "New" });
  const { id } = store.shown!.items.find(({ number }) => number === 0)!;
  store.act({ do: "comment", id, text: "Long thoughts" });
  store.act({ do: "state", id, is: "done" });
  await until(() => refused().length === 2, "two refusals");
  assert.deepEqual(refused().map(({ act }) => act?.do), ["add", "comment"]);
});

test("a work item that changes while it is first read is read again, and shows the act that was answered meanwhile", async () => {
  const { id } = some(() => true);
  const through = globalThis.fetch;
  let let_: () => void = () => {};
  const held = new Promise<void>((over) => (let_ = over));
  let made: () => void = () => {};
  const isMade = new Promise<void>((over) => (made = over));
  let asked = 0;
  // The first answer is made before the comment, and comes after it.
  globalThis.fetch = async (path, options) => {
    const isFirst = String(path).endsWith("/item") && asked++ === 0;
    const response = await through(path, options);
    if (isFirst) await (made(), held);
    return response;
  };
  const close = store.opened(id);
  await isMade;
  store.act({ do: "comment", id, text: "Meanwhile" });
  await answered();
  let_();
  await until(() => !!store.whole(id), "the work item whole");
  assert.equal(store.whole(id)!.comments.at(-1)?.text, "Meanwhile");
  await until(() => asked === 2, "it read again");
  await new Promise((over) => setTimeout(over, 100));
  assert.equal(asked, 2);
  assert.equal(store.whole(id)!.comments.filter(({ text }) => text === "Meanwhile").length, 1);
  close();
  globalThis.fetch = through;
});

test("a board that begins its positions anew is not asked for the old ones", async () => {
  const { id } = some(() => true);
  const close = store.opened(id);
  await until(() => !!store.whole(id), "the work item whole");
  elsewhere(board(), { do: "comment", id, text: "More" });
  await current();
  await until(() => store.whole(id)!.comments.at(-1)?.text === "More", "the comment");
  close();
  board().forget();
  board().position = 1;
  store.forget();
  store.load(await ask("board", { team_ref: TEAMS.ours }));
  const before = server.asked.get("item")!;
  store.opened(id)();
  await new Promise((over) => setTimeout(over, 300));
  assert.ok(server.asked.get("item")! - before <= 1);
});

const keys = () => store.shown!.lists.map(({ key }) => key);

test("tags and lists that were changed with no server leave alone what somebody else did meanwhile", async () => {
  const { id, tags } = some(({ tags }) => tags.length > 0);
  const [first, ...rest] = tags;
  server.switches.down = true;
  store.act({ do: "tag", id, add: ["mine"], remove: [first!] });
  store.act({ do: "lists", was: keys(), lists: keys().toReversed() });
  elsewhere(board(), { do: "tag", id, add: ["theirs"], remove: [] });
  const now = board().lists.map(({ key }) => key);
  elsewhere(board(), { do: "lists", was: now, lists: [...now, "Blocked"] });
  const lists = structuredClone(board().lists);
  server.switches.down = false;
  await current();
  assert.deepEqual(shown(id).tags, [...rest, "theirs", "mine"]);
  store.hurry();
  await answered();
  assert.deepEqual(there(id).tags, [...rest, "theirs", "mine"]);
  assert.deepEqual(board().lists, lists);
  assert.deepEqual(refused().map(({ text }) => text), ["Somebody else has changed the board's lists. Look at them as they are now, and do it again."]);
  await until(() => keys().join() === lists.map(({ key }) => key).join(), "the lists as they are");
  // The tags are put back without somebody else's.
  store.undo();
  await answered();
  assert.deepEqual(there(id).tags.toSorted(), [first!, ...rest, "theirs"].toSorted());
  store.act({ do: "lists", was: keys(), lists: keys().filter((key) => key !== "blocked") });
  await answered();
});

test("an undo puts back a tag in its own letters, and says so when nothing was changed", async () => {
  const { id } = some(() => true);
  const tag = async (add: string[], remove: string[]) => {
    store.act({ do: "tag", id, add, remove });
    await answered();
  };
  await tag(["plain"], shown(id).tags);
  await tag(["Plain"], ["plain"]);
  assert.deepEqual(there(id).tags, ["Plain"]);
  store.undo();
  await answered();
  assert.deepEqual(there(id).tags, ["plain"]);
  await tag(["Plain"], []);
  store.undo();
  await answered();
  assert.deepEqual(there(id).tags, ["plain"]);
  assert.deepEqual(refused().map(({ text }) => text), ["It changed nothing, so there is nothing to put back."]);
});

test("a text that the board cleans is put back, and can be changed again at once", async () => {
  const { id, title } = some(() => true);
  const typed = "One line\r\nand another";
  store.act({ do: "edit", id, title: { was: title, is: typed } });
  await answered();
  assert.notEqual(there(id).title, typed);
  assert.equal(shown(id).title, there(id).title);
  store.act({ do: "edit", id, description: { was: there(id).description ?? "", is: `One\r\n${typed}` } });
  await answered();
  store.act({ do: "edit", id, description: { was: `One\r\n${typed}`, is: "Two" } });
  await answered();
  assert.equal(there(id).description, "Two");
  store.act({ do: "tag", id, add: [typed], remove: [] });
  await answered();
  for (let left = 4; left > 0; left--) {
    store.undo();
    await answered();
  }
  assert.deepEqual(refused(), []);
  assert.equal(there(id).title, title);
  store.act({ do: "rename-list", list: "todo", name: typed });
  await answered();
  store.undo();
  await answered();
  assert.deepEqual(refused(), []);
  assert.equal(board().lists.find(({ key }) => key === "todo")!.name, "Todo");
});

test("a work item that the server did not have for a while is read once its board has it again", async () => {
  const { id } = some(() => true);
  const had = board().held.get(id)!;
  board().held.delete(id);
  const anew = async () => {
    board().forget();
    store.forget();
    store.load(await ask("board", { team_ref: TEAMS.ours }));
  };
  const close = store.opened(id);
  await until(() => store.isMissing(id), "it missing");
  await anew();
  await until(() => store.isMissing(id), "it missing still, and asked for again while it is open");
  board().held.set(id, had);
  await anew();
  await until(() => !!store.whole(id), "the work item whole");
  close();
  board().held.delete(id);
  await anew();
  store.opened(id)();
  await until(() => store.isMissing(id), "it missing again");
  board().held.set(id, had);
  await anew();
  assert.equal(store.isMissing(id), false, "nor is one that is not open");
});

test("a comment is there once when the positions begin anew before its work item is read again", async () => {
  const { id } = some(() => true);
  const close = store.opened(id);
  await until(() => !!store.whole(id), "the work item whole");
  server.switches.failing.set("item", { code: "unavailable", message: "Not now.", retryable: true });
  store.act({ do: "comment", id, text: "Only once" });
  await answered();
  const count = () => store.whole(id)!.comments.filter(({ text }) => text === "Only once").length;
  assert.equal(count(), 1);
  board().position = 1;
  board().forget();
  store.forget();
  store.load(await ask("board", { team_ref: TEAMS.ours }));
  assert.equal(count(), 1);
  server.switches.failing.delete("item");
  const before = server.asked.get("item")!;
  await until(() => server.asked.get("item")! > before, "it read again");
  await new Promise((over) => setTimeout(over, 50));
  assert.equal(count(), 1);
  close();
});

/** The open work items of a list as this tab has them in the board's order. */
const listed = (list: string) => seenIn(store.shown!, { list: [list] }).map(({ id }) => id);
/** The same as the server has them. */
const listedThere = (list: string) =>
  [...board().held.values()].map(({ whole }) => whole).filter((one) => one.list === list && one.state === "open" && one.stands !== "later" && !one.kind)
    .sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);
const moved = (ids: string[], id: string, to: number) => ids.filter((one) => one !== id).toSpliced(to, 0, id);

test("a work item is where it was put at once, and still there once the server has said where that is", async () => {
  const before = listed("todo");
  assert.ok(before.length > 6);
  const act = (id: string, to: number) => {
    const others = listed("todo").filter((one) => one !== id);
    const [after, next] = [others[to - 1], others[to]];
    store.act({ do: "move", id, list: "todo", place: { ...(after && { after }), ...(next && { before: next }) } });
  };
  // Three into one gap and one to each end, before the server has answered any.
  let want = before;
  for (const [from, to] of [[5, 2], [4, 2], [6, 2], [3, 0], [0, before.length - 1]] as const) {
    const id = want[from]!;
    act(id, to);
    want = moved(want, id, to);
    assert.deepEqual(listed("todo"), want);
  }
  await answered();
  assert.deepEqual(listed("todo"), want);
  assert.deepEqual(listedThere("todo"), want);
  // And each is put back, the last one first.
  for (let times = 0; times < 5; times++) store.undo();
  await answered();
  assert.deepEqual(refused(), []);
  assert.deepEqual(listedThere("todo"), before);
  assert.deepEqual(listed("todo"), before);
});

test("an undo right after two moves of one work item goes back over both", async () => {
  server.switches.slow = 60;
  const before = listed("todo");
  const id = before[3]!;
  store.act({ do: "move", id, list: "todo", place: "top" });
  store.act({ do: "move", id, list: "todo", place: "bottom" });
  assert.equal(listed("todo").at(-1), id);
  store.undo();
  assert.equal(listed("todo")[0], id);
  await answered();
  assert.equal(listedThere("todo")[0], id);
  store.undo();
  await answered();
  assert.deepEqual([listed("todo"), listedThere("todo")], [before, before]);
  assert.deepEqual(refused(), []);
});

test("an undo takes a card back to its list and its place there, whether it ever was placed or not", async () => {
  const before = listed("todo");
  const [never, placed] = [before[1]!, before[4]!];
  store.act({ do: "move", id: placed, list: "todo", place: "top" });
  await answered();
  const order = listed("todo");
  for (const id of [never, placed]) {
    store.act({ do: "move", id, list: "doing", place: "top" });
    assert.equal(listed("doing")[0], id);
    await answered();
    store.undo();
    await answered();
    assert.deepEqual([listed("todo"), listedThere("todo")], [order, order]);
  }
  store.undo();
  await answered();
  assert.deepEqual(listedThere("todo"), before);
});

test("an undo leaves a card alone that somebody has put elsewhere since", async () => {
  const id = listed("todo")[3]!;
  store.act({ do: "move", id, list: "todo", place: "top" });
  await answered();
  elsewhere(board(), { do: "move", id, list: "todo", place: "bottom" });
  await current();
  store.undo();
  assert.match(refused()[0]!.text, /Somebody has changed that since/);
  await answered();
  assert.equal(listedThere("todo").at(-1), id);
});

test("beside a neighbour that has left the list the other one counts, and with neither it is refused and taken back", async () => {
  const before = listed("todo");
  const [id, after, next] = [before[0]!, before[4]!, before[5]!];
  elsewhere(board(), { do: "move", id: after, list: "doing" });
  store.act({ do: "move", id, list: "todo", place: { after, before: next } });
  await answered();
  await current();
  assert.equal(listed("todo").indexOf(id), listed("todo").indexOf(next) - 1);
  const was = listed("todo");
  for (const one of [was[4]!, was[5]!]) elsewhere(board(), { do: "move", id: one, list: "doing" });
  store.act({ do: "move", id: was[0]!, list: "todo", place: { after: was[4]!, before: was[5]! } });
  await until(() => refused().length > 0, "a refusal");
  await current();
  assert.equal(listed("todo")[0], was[0]);
});

test("a new work item comes last, and one can be put after it before it has a number", async () => {
  server.switches.slow = 60;
  const id = listed("todo")[0]!;
  store.act({ do: "add", title: "The newest", list: "todo" });
  const newest = listed("todo").at(-1)!;
  assert.match(newest, /^new-/);
  store.act({ do: "move", id, list: "todo", place: { after: newest } });
  assert.deepEqual(listed("todo").slice(-2), [newest, id]);
  await answered();
  assert.equal(there(listedThere("todo").at(-2)!).title, "The newest");
  assert.equal(listedThere("todo").at(-1), id);
  assert.deepEqual(listed("todo"), listedThere("todo"));
});

test("a move that says no place stands by its number at once, and its undo gives it no place it never had", async () => {
  const id = listed("todo")[4]!;
  store.act({ do: "move", id, list: "todo", place: "top" });
  await answered();
  server.switches.slow = 60;
  store.act({ do: "move", id, list: "doing" });
  const at = listed("doing").indexOf(id);
  assert.ok(at > 0, "not at the top, which it has in the other list");
  store.act({ do: "move", id, list: "review" });
  await answered();
  store.undo();
  assert.equal(listed("doing").indexOf(id), at);
  await answered();
  assert.deepEqual([listed("doing").indexOf(id), listedThere("doing").indexOf(id)], [at, at]);
  store.undo();
  await answered();
  assert.equal(listedThere("todo")[0], id);
  assert.deepEqual(refused(), []);
});

test("an undo of a move leaves a card alone that somebody has put elsewhere in the new list", async () => {
  const id = listed("todo")[4]!;
  store.act({ do: "move", id, list: "doing" });
  await answered();
  elsewhere(board(), { do: "move", id, list: "doing", place: "top" });
  await current();
  store.undo();
  await answered();
  assert.match(refused()[0]!.text, /Somebody has changed that since/);
  assert.equal(listedThere("doing")[0], id);
});

test("new work items stand in the order they were made in, and one goes between two of them", async () => {
  server.switches.slow = 20;
  const id = listed("todo")[0]!;
  for (let n = 0; n < 12; n++) store.act({ do: "add", title: `New ${n}`, list: "todo" });
  const titles = () => listed("todo").slice(-13).map((id) => shown(id).title);
  assert.deepEqual(titles().slice(1), Array.from({ length: 12 }, (_, n) => `New ${n}`));
  const [after, next] = listed("todo").slice(-2) as [string, string];
  store.act({ do: "move", id, list: "todo", place: { after, before: next } });
  const want = titles();
  assert.deepEqual(want.slice(-3), ["New 10", shown(id).title, "New 11"]);
  await answered();
  assert.deepEqual(titles(), want);
  assert.deepEqual(listed("todo"), listedThere("todo"));
});

test("what is on the page keeps its order while the server answers one act after the other", async () => {
  const [a, b, , , x, y] = listed("todo") as [string, string, string, string, string, string];
  server.switches.slow = 40;
  store.act({ do: "move", id: x, list: "todo", place: { after: a, before: b } });
  store.act({ do: "move", id: y, list: "todo", place: { after: x, before: b } });
  const seen = new Set<string>();
  const stop = store.subscribe(() => void seen.add(listed("todo").slice(0, 4).join()));
  await answered();
  stop();
  assert.deepEqual([...seen], [[a, x, y, b].join()]);
});

test("a card that goes to the finished list is the first there at once", async () => {
  const id = listed("todo")[0]!;
  const first = () => columns(store.shown!, {}).find(({ list }) => list.key === "done")!.items[0]!.id;
  store.act({ do: "move", id, list: "done" });
  assert.equal(first(), id);
  await answered();
  assert.equal(first(), id);
});

test("a gap with no room left refuses, and the card is back where it was", async () => {
  const [a, , , id] = listed("todo") as [string, string, string, string];
  const held = board().held;
  const before = listed("todo");
  // Two that no point fits between.
  const [one, two] = [held.get(before[1]!)!, held.get(before[2]!)!];
  const point = `5${"0".repeat(254)}`;
  Object.assign(one, { put: { list: "todo", at: `${point}1` } });
  Object.assign(two, { put: { list: "todo", at: `${point}2` } });
  store.act({ do: "move", id, list: "todo", place: { after: one.whole.id, before: two.whole.id } });
  await until(() => refused().length > 0, "a refusal");
  assert.match(refused()[0]!.text, /no room left/);
  assert.deepEqual([listed("todo")[0], listed("todo")[3]], [a, id]);
});

test("what was done to a card just added is put back, though it had another name here", async () => {
  server.switches.slow = 20;
  store.act({ do: "add", title: "Just now", list: "todo" });
  const id = listed("todo").at(-1)!;
  store.act({ do: "tag", id, add: ["fresh"], remove: [] });
  store.act({ do: "move", id, list: "doing" });
  await answered();
  for (let times = 0; times < 2; times++) store.undo();
  await answered();
  assert.deepEqual(refused(), []);
  assert.deepEqual([there(store.now(id)).list, there(store.now(id)).tags], ["todo", []]);
});

test("two undos one right after the other take a work item back over both its moves", async () => {
  const id = listed("todo")[1]!;
  for (const list of ["doing", "review"]) {
    store.act({ do: "move", id, list });
    await answered();
  }
  store.undo();
  store.undo();
  await answered();
  assert.deepEqual(refused(), []);
  assert.equal(there(id).list, "todo");
});

test("an undo takes no card to a list that a refused act would have taken it to", async () => {
  const id = listed("todo")[3]!;
  server.switches.slow = 30;
  server.switches.refuse = { code: "conflict", message: "No.", retryable: false, details: { reason: "neighbours_gone" } };
  store.act({ do: "move", id, list: "doing" });
  store.act({ do: "move", id, list: "review" });
  await answered();
  assert.deepEqual([there(id).list, refused().length], ["review", 1]);
  store.undo();
  await answered();
  assert.deepEqual([there(id).list, listedThere("todo").indexOf(id)], ["todo", 3]);
});

test("an undo pressed before a refusal takes the card back to where it was before the refused move", async () => {
  const before = listed("todo");
  const id = before[3]!;
  server.switches.slow = 30;
  server.switches.refuse = { code: "conflict", message: "No.", retryable: false, details: { reason: "no_room" } };
  store.act({ do: "move", id, list: "todo", place: "top" });
  store.act({ do: "move", id, list: "todo", place: "bottom" });
  // Back to the place of the first move, which the server has not refused yet.
  store.undo();
  await answered();
  assert.deepEqual(refused().map(({ text }) => text), ["No."]);
  assert.deepEqual([listed("todo"), listedThere("todo")], [before, before]);
});

test("whatever is done to a few cards, the page has the server's order, and undoing it all gives the first one back", async () => {
  const lists = ["todo", "doing", "review", "done"];
  const orders = (items: Item[]) =>
    lists.map((list) => items.filter((item) => item.list === list && !item.kind && !hasEnded(item)).sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id));
  const page = () => orders([...store.shown!.byId.values()]);
  const atServer = () => orders([...board().held.values()].map(({ whole: { files: _, ...whole } }) => ({ ...whole, comments: 0 })));
  const cards = lists.flatMap((list) => listed(list).slice(0, 2));
  for (let seed = 1; seed <= 40; seed++) {
    const roll = dice(seed * 7919);
    const what: string[] = [`seed ${seed}`];
    const first = page();
    const own = [...cards];
    server.switches.slow = roll(3) * 2;
    for (let left = 3 + roll(12); left > 0; left--) {
      const id = store.now(own[roll(own.length)]!);
      const list = lists[roll(lists.length)]!;
      const kind = roll(8);
      if (kind === 0) {
        store.act({ do: "add", title: `Seed ${seed}`, list });
        own.push(listed(list).at(-1)!);
      } else if (kind === 1) store.undo();
      else if (hasEnded(shown(id))) continue;
      else if (kind < 4) store.act({ do: "move", id, list });
      else {
        const others = listed(list).filter((one) => one !== id);
        const at = roll(4);
        const [after, before] = [others[at - 1], others[at]];
        store.act({ do: "move", id, list, place: kind === 4 ? "top" : kind === 5 ? "bottom" : { ...(after && { after }), ...(before && { before }) } });
      }
      what.push(`${kind} ${id} ${list}`);
      if (roll(3) === 0) await new Promise((over) => setTimeout(over, roll(6)));
    }
    await answered();
    assert.deepEqual(page(), atServer(), what.join("; "));
    assert.ok(refused().every(({ text }) => text === "There is nothing to undo."), what.join("; "));
    notices.length = 0;
    while (!refused().length) {
      store.undo();
      if (roll(2)) await answered();
    }
    await answered();
    assert.deepEqual(refused().map(({ text }) => text), ["There is nothing to undo."], what.join("; "));
    assert.deepEqual([page(), atServer()], [first, first], what.join("; "));
    notices.length = 0;
  }
});

test("the writes of one edit are told of once, and one undo puts all of them back", async () => {
  const { id, title } = some(({ list }) => list === "todo");
  const heard: unknown[] = [];
  const write = (was: string, is: string) => store.act({ do: "edit", id, title: { was, is } }, { edit: "one", heard: (refusal) => (heard.push(refusal), false) });
  write(title, "First");
  await answered();
  write("First", "Second");
  assert.deepEqual(notices, []);
  store.edited("one");
  store.edited("one");
  assert.equal(notices.length, 1);
  await answered();
  assert.deepEqual(heard, [undefined, undefined]);
  store.undo();
  await answered();
  assert.equal(there(id).title, title);
  assert.equal(shown(id).title, title);
});

test("an edit whose second write is refused is put back to what was there before the first", async () => {
  const { id, title } = some(({ list }) => list === "todo");
  store.act({ do: "edit", id, title: { was: title, is: "First" } }, { edit: "one" });
  await answered();
  server.switches.refuse = { code: "invalid_input", message: "No.", retryable: false };
  store.act({ do: "edit", id, title: { was: "First", is: "Second" } }, { edit: "one", heard: () => true });
  store.edited("one");
  await answered();
  assert.deepEqual(refused(), [], "who heard it says it");
  store.undo();
  await answered();
  assert.equal(there(id).title, title);
});

test("an act goes out in a request that outlives its page, but for one that no browser would take", async () => {
  const { id, title } = some(({ list }) => list === "todo");
  const asked: (boolean | undefined)[] = [];
  const real = globalThis.fetch;
  globalThis.fetch = (to, init) => (asked.push(init?.keepalive), real(to, init));
  try {
    store.act({ do: "edit", id, title: { was: title, is: "Short" } });
    assert.equal(store.waits, false, "nobody has to stay for it");
    await answered();
    store.act({ do: "comment", id, text: "\u00e9".repeat(31_000) });
    assert.equal(store.waits, true);
    await answered();
  } finally {
    globalThis.fetch = real;
  }
  assert.deepEqual(asked, [true, undefined]);
});
