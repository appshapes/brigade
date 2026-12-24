// The store against the stand-in: what is on the page at once, what is taken back, and what an undo puts back.

import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import { ask } from "../src/core/ask.ts";
import { Store, type Notice } from "../src/core/store.ts";
import type { Act, Changes, Item } from "../src/shapes.ts";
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

const board = () => server.boards.get(TEAMS.ours)!;
const shown = (id: string) => store.shown!.byId.get(id)!;
const there = (id: string) => board().held.get(id)!.whole;
const some = (fits: (item: Item) => boolean) => store.shown!.items.find((item) => !item.kind && !item.closed && fits(item))!;
const refused = () => notices.filter(({ kind }) => kind !== "done");
async function until(true_: () => boolean, what: string): Promise<void> {
  const end = Date.now() + 10_000;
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

test("an act is on the page at once, and at the server after it", async () => {
  const { id } = some(({ list }) => list === "todo");
  store.act({ do: "move", id, list: "done" });
  assert.equal(shown(id).list, "done");
  assert.equal(there(id).list, "todo");
  await answered();
  assert.equal(there(id).list, "done");
  assert.equal(shown(id).list, "done");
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
  ["edit", ({ id, title }) => ({ do: "edit", id, title: { was: title, is: "Other words" } })],
  ["close", ({ id }) => ({ do: "close", id })],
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
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: ["todo", "doing", "review", "done"] });
  await answered();
  store.undo();
  assert.deepEqual(store.shown!.lists, was);
  await answered();
  assert.deepEqual(board().lists, was);
});

test("an undo says that the roadmap item it was under is closed", async () => {
  const { id, roadmap } = some((item) => !!item.roadmap && !shown(item.roadmap).closed);
  store.act({ do: "put", id, roadmap: null });
  await answered();
  elsewhere(board(), { do: "close", id: roadmap! });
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
  store.act({ do: "lists", was: store.shown!.lists.map(({ key }) => key), lists: ["todo", "doing", "review", "done"] });
  await answered();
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
  store.act({ do: "close", id });
  await until(() => refused().length === 2, "two refusals");
  assert.deepEqual(refused().map(({ act }) => act?.do), ["add", "comment"]);
});

test("a work item that changes while it is first read is read again, and shows the act that was answered meanwhile", async () => {
  const { id } = some(() => true);
  const through = globalThis.fetch;
  let let_: () => void = () => {};
  const held = new Promise<void>((over) => (let_ = over));
  let asked = 0;
  // The first answer is made before the comment, and comes after it.
  globalThis.fetch = async (path, options) => {
    const isFirst = String(path).endsWith("/item") && asked++ === 0;
    const response = await through(path, options);
    if (isFirst) await held;
    return response;
  };
  const close = store.opened(id);
  await new Promise((over) => setTimeout(over, 50));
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
