// The store on projects and requirements, against the stand-in: what is on the page at once, what is taken back, what an undo
// puts back, and what a requirement is called before the server has named it.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, test } from "node:test";
import { ask } from "../src/core/ask.ts";
import { ofProject, ofRequirement, onProject } from "../src/core/named.ts";
import { Store, type Notice } from "../src/core/store.ts";
import type { Changes, Item, Project, Requirement } from "../src/shapes.ts";
import { HARBOUR, LANTERN, requirement, withProjects } from "../standin/made.ts";
import { standIn, TEAMS, type StandIn } from "../standin/server.ts";

let server: StandIn;
let store: Store;
let notices: Notice[];
const real = globalThis.fetch;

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
beforeEach(async () => {
  Object.assign(server.switches, { refuse: undefined, lose: false, slow: 0, down: false });
  store = new Store(TEAMS.ours);
  notices = [];
  store.onNotice((notice) => notices.push(notice));
  store.load(await ask("board", { team_ref: TEAMS.ours }));
  store.opened(ofProject(LANTERN));
  await until(() => !!store.shown!.pages.get(LANTERN), "the project read");
});
afterEach(() => store.drop());

async function until(true_: () => boolean, what: string): Promise<void> {
  const end = Date.now() + 10_000;
  while (!true_()) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 2));
  }
}
const on = (nth: number) => ofRequirement(LANTERN, requirement(nth));
const page = (): Project => store.shown!.pages.get(LANTERN)!;
const of = (project: Project, id: string): Requirement => project.requirements.find((one) => one.id === id)!;
const shown = (nth: number) => of(page(), requirement(nth));
const there = (nth: number) => of(server.boards.get(TEAMS.ours)!.projects.page(LANTERN), requirement(nth));
const order = (project: Project) => [...project.requirements].sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ label }) => label);
const answered = () => until(() => store.shown!.unsent === 0, "every act answered");
/** The page is read again after an act: until then the act is laid over what was read before it. */
const same = (what: string) => until(() => JSON.stringify(page()) === JSON.stringify(server.boards.get(TEAMS.ours)!.projects.page(LANTERN)), what);

test("a mark is on the page at once, and is the server's after it", async () => {
  store.act({ do: "mark-requirement", id: on(4), is: "in_part", does: "Notes.", does_not: "Lists." });
  assert.deepEqual([shown(4).reads, shown(4).mark?.does, there(4).reads], ["in_part", "Notes.", "unsaid"]);
  await answered();
  await same("the page as the server has it");
  assert.deepEqual([shown(4).reads, there(4).mark?.does_not], ["in_part", "Lists."]);
});

test("a doubt is answered at once with one word", async () => {
  assert.ok(shown(5).doubt);
  store.act({ do: "same-requirement", id: on(5) });
  assert.equal(shown(5).doubt, undefined);
  await answered();
  await same("the answer");
  assert.ok(there(5).same);
});

test("an answer that settles a doubt the page did not show says so, and one that it showed is not told of", async () => {
  const goal = there(2).served_by!.find(({ stands }) => stands === "lists")!;
  assert.equal(shown(2).doubt, undefined);
  // This page has not heard of it.
  theirs({ do: "state", id: goal.id, is: "dropped" });
  store.act({ do: "same-requirement", id: on(2) });
  await answered();
  await until(() => notices.some(({ text }) => text === `Your answer on R2 counts for this too, which the page had not shown yet: ${goal.number} “${goal.title}” was dropped.`), "what it says");
  for (const is of ["open", "dropped"] as const) theirs({ do: "state", id: goal.id, is });
  store.load(await ask("board", { team_ref: TEAMS.ours }));
  await until(() => !!shown(2).doubt, "the doubt on the page");
  const told = notices.length;
  store.act({ do: "mark-requirement", id: on(2), is: "holds" });
  await answered();
  assert.equal(there(2).doubt, undefined);
  assert.ok(!notices.slice(told).some(({ text }) => text.includes("counts for this too")));
});

test("a refused mark is taken back, and says why", async () => {
  const had = shown(7).reads;
  server.switches.refuse = { code: "invalid_input", message: "No.", retryable: false };
  store.act({ do: "mark-requirement", id: on(7), is: "holds" });
  assert.equal(shown(7).reads, "holds");
  await until(() => notices.some(({ kind }) => kind === "refused"), "the refusal");
  assert.equal(shown(7).reads, had);
});

test("a requirement that is added can be used before it has a name, and is there once", async () => {
  server.switches.slow = 30;
  const count = page().requirements.length;
  const id = store.act({ do: "add-requirement", project: ofProject(LANTERN), title: "Print a note", heading: "Notes" })!;
  store.act({ do: "mark-requirement", id, is: "does_not_hold" });
  const now = () => of(page(), onProject(store.now(id))!.requirement!);
  assert.deepEqual([now().title.text, now().reads, page().requirements.length], ["Print a note", "not_yet", count + 1]);
  await answered();
  await same("the new one");
  assert.deepEqual([now().title.text, now().reads, now().label, page().requirements.length], ["Print a note", "not_yet", `R${count + 1}`, count + 1]);
  assert.ok(!store.now(id).includes("new-"));
});

test("an edit of one that is marked is put back, and one that asks for something else is not", async () => {
  const [was, id] = [shown(1).title.text, on(1)];
  // It is marked, so it says that only its wording is another.
  store.act({ do: "edit", id, title: { was, is: "Said better" }, wording: true });
  assert.equal(shown(1).title.text, "Said better");
  await answered();
  assert.equal(there(1).title.text, "Said better");
  store.undo();
  await answered();
  await same("the title from before");
  assert.equal(there(1).title.text, was);
  // Where nothing was said yet, and somebody says that it holds before the undo.
  const text = there(3).title.text;
  store.act({ do: "edit", id: on(3), title: { was: text, is: "Said otherwise" } });
  const { undo } = notices.at(-1)!;
  store.act({ do: "mark-requirement", id: on(3), is: "holds" });
  await answered();
  store.undo(undo);
  await answered();
  assert.equal(there(3).title.text, text);
  store.act({ do: "edit", id, title: { was, is: "Something else" }, demand: true });
  await answered();
  store.undo();
  assert.equal(notices.at(-1)!.kind, "not undone");
});

test("one is moved to a place and to a heading, and an undo takes it back to both", async () => {
  const [had, heading] = [order(page()), shown(2).heading];
  store.act({ do: "place-requirement", id: on(2), heading: "On a phone", place: { after: on(12) } });
  const moved = order(page());
  assert.deepEqual([moved.indexOf("R2") - moved.indexOf("R12"), shown(2).heading], [1, "On a phone"]);
  await answered();
  await same("the new place");
  store.undo();
  await answered();
  await same("the old place");
  assert.deepEqual([order(page()), shown(2).heading], [had, heading]);
});

test("what an item serves and whose it is are put back, and leave alone what was said since", async () => {
  const item = store.shown!.items.find(({ project, kind }) => kind && !project)!;
  store.act({ do: "in-project", id: item.id, project: ofProject(LANTERN) });
  store.act({ do: "serves", id: item.id, add: [on(9)], remove: [] });
  const now = () => store.shown!.byId.get(item.id)!;
  assert.deepEqual([now().project, now().serves], [LANTERN, [requirement(9)]]);
  assert.ok(shown(9).served_by!.some(({ id }) => id === item.id));
  await answered();
  store.undo();
  await answered();
  assert.deepEqual([now().project, now().serves ?? []], [LANTERN, []]);
  store.undo();
  await answered();
  assert.equal(now().project, undefined);
});

test("what cannot be taken back says so", async () => {
  store.act({ do: "comment-requirement", id: on(6), text: "Seen." });
  store.act({ do: "comment-project", id: ofProject(LANTERN), text: "Seen too." });
  assert.deepEqual(notices.map(({ undo }) => undo), [undefined, undefined]);
  await answered();
  await same("both comments");
  store.act({ do: "drop-project", id: ofProject(HARBOUR), dropped: true });
  await answered();
  store.undo();
  await answered();
  assert.equal(server.boards.get(TEAMS.ours)!.projects.page(HARBOUR).dropped ?? false, false);
});

test("a finished piece of work asks of what it serves, once", async () => {
  const item = store.shown!.items.find(({ serves }) => serves?.includes(requirement(8)))
    ?? store.shown!.items.find(({ project, kind, stands }) => kind && project === LANTERN && stands !== "done")!;
  if (!item.serves?.includes(requirement(8))) store.act({ do: "serves", id: item.id, add: [on(8)], remove: [] });
  store.act({ do: "state", id: item.id, is: "done" });
  await answered();
  const asked = notices.flatMap((notice) => (notice.kind === "to say" ? (notice.to_say ?? []) : []));
  assert.deepEqual(asked.filter(({ id }) => id === on(8)).length, 1);
});

// Beside somebody else

const board = () => server.boards.get(TEAMS.ours)!;
const theirs = (act: Parameters<ReturnType<typeof board>["act"]>[1]) => board().act(`theirs ${Math.random()}`, act, { person: board().people[1]! });
/** Takes what the board has by now, which may come before the answer to an act. */
const current = async (): Promise<void> => store.take((await ask("changes", { team_ref: TEAMS.ours, after: store.cursor, wait_seconds: 0 })) as Changes);
const put = async (name: string) => {
  theirs({ do: "rename-project", id: LANTERN, name });
  await current();
};

test("a project's name goes over nobody else's, and neither does an undo of it", async () => {
  await put("Lantern");
  store.act({ do: "edit", id: ofProject(LANTERN), title: { was: "Lamp", is: "Mine" } });
  await until(() => notices.some(({ kind }) => kind === "refused"), "the refusal");
  assert.equal(notices.at(-1)!.conflict?.title?.is, "Mine");
  assert.equal(board().projects.page(LANTERN).name, "Lantern");
  store.act({ do: "edit", id: ofProject(LANTERN), title: { was: "Lantern", is: "Mine" } });
  await answered();
  assert.equal(board().projects.page(LANTERN).name, "Mine");
  await put("Theirs");
  store.undo();
  await answered();
  assert.equal(notices.at(-1)!.kind, "not undone");
  assert.equal(board().projects.page(LANTERN).name, "Theirs");
  await put("Lantern");
});

test("with a requirement that is refused goes what was done on it, and its texts are told", async () => {
  server.switches.slow = 60;
  const had = JSON.stringify(page());
  server.switches.refuse = { code: "invalid_input", message: "No.", retryable: false };
  const id = store.act({ do: "add-requirement", project: ofProject(LANTERN), title: "Never there" })!;
  store.act({ do: "comment-requirement", id, text: "Said of it." });
  store.act({ do: "place-requirement", id, place: "top" });
  await answered();
  const refused = notices.filter(({ kind }) => kind === "refused");
  assert.deepEqual(refused.map(({ act }) => act!.do), ["add-requirement", "comment-requirement"]);
  assert.equal(JSON.stringify(page()), had);
});

test("a move is put back until somebody else has moved it, also one of a requirement that was only just added", async () => {
  const start = order(page());
  store.act({ do: "place-requirement", id: on(6), place: { after: on(7) } });
  await answered();
  theirs({ do: "place-requirement", id: requirement(6), place: "bottom" });
  await current();
  await same("their place");
  store.undo();
  assert.equal(notices.at(-1)!.kind, "not undone");
  assert.equal(order(page()).at(-1), "R6");
  theirs({ do: "place-requirement", id: requirement(6), place: { after: requirement(5) } });
  await current();
  await same("where it was");
  assert.deepEqual(order(page()), start);
  // Its heading is another by then.
  store.act({ do: "place-requirement", id: on(6), heading: "Mine" });
  await answered();
  theirs({ do: "place-requirement", id: requirement(6), heading: "Sharing" });
  await current();
  await same("their heading");
  store.undo();
  assert.equal(notices.at(-1)!.kind, "not undone");
  assert.equal(shown(6).heading, "Sharing");
  server.switches.slow = 40;
  const id = store.act({ do: "add-requirement", project: ofProject(LANTERN), title: "Added and moved" })!;
  const last = order(page()).length - 1;
  store.act({ do: "place-requirement", id, place: { before: on(12) } });
  await answered();
  await same("the one that was added");
  store.undo();
  await answered();
  await same("its first place");
  assert.equal([...page().requirements].sort((a, b) => (a.place < b.place ? -1 : 1)).findIndex(({ title }) => title.text === "Added and moved"), last);
});

test("what is said and what asks for something else are there at once, and once, whichever answer comes first", async () => {
  const over = store.openedWhole(on(10));
  await until(() => !!store.wholeRequirement(on(10)), "what was said of it");
  const texts = () => store.wholeRequirement(on(10))!.comments.map(({ text }) => text);
  const [count, comments, project] = [page().requirements.length, shown(10).comments, page().comments.length];
  server.switches.slow = 150;
  const id = store.act({ do: "add-requirement", project: ofProject(LANTERN), title: "Only one of it" })!;
  store.act({ do: "comment-requirement", id: on(10), text: "Once." });
  store.act({ do: "comment-project", id: ofProject(LANTERN), text: "Once too." });
  store.act({ do: "edit", id: on(10), title: { was: shown(10).title.text, is: "Something else in its place" }, demand: true });
  const look = () => {
    assert.equal(page().requirements.length, count + 2);
    assert.equal(page().requirements.filter(({ title }) => title.text === "Something else in its place").length, 1);
    assert.deepEqual([shown(10).comments, page().comments.length], [comments + 1, project + 1]);
    assert.equal(texts().filter((text) => text === "Once.").length, 1);
    assert.equal(shown(10).replaced_by!.length, 1);
  };
  look();
  const stop = store.subscribe(look);
  while (store.shown!.unsent > 0) {
    await current();
    look();
    await new Promise((over) => setTimeout(over, 5));
  }
  await same("everything as the server has it");
  stop();
  look();
  assert.equal(page().comments.at(-1)!.text, "Once too.");
  assert.equal(store.keyOf(store.now(id)), id);
  over();
});

test("an act stays on the page until what is read of the project has it", async () => {
  const seen: string[] = [];
  const stop = store.subscribe(() => seen.push(shown(12).reads));
  store.act({ do: "mark-requirement", id: on(12), is: "dropped" });
  await answered();
  await same("the mark");
  stop();
  assert.deepEqual([...new Set(seen)], ["dropped"]);
});

test("what an item is of and what it serves stay as somebody else has said since", async () => {
  const item = store.shown!.items.find(({ project, kind, in_project }) => !kind && !project && !in_project)!;
  store.act({ do: "in-project", id: item.id, project: ofProject(LANTERN) });
  await answered();
  theirs({ do: "in-project", id: item.id, project: HARBOUR });
  await current();
  store.undo();
  assert.equal(notices.at(-1)!.kind, "not undone");
  assert.equal(store.shown!.byId.get(item.id)!.project, HARBOUR);
  // One that it served before is not taken off with what was added.
  store.act({ do: "serves", id: item.id, add: [on(1)], remove: [] });
  await answered();
  store.act({ do: "serves", id: item.id, add: [on(1), on(2)], remove: [] });
  await answered();
  store.undo();
  await answered();
  assert.deepEqual(store.shown!.byId.get(item.id)!.serves, [requirement(1)]);
});

test("a project is read again after a failure, and when the server begins its positions anew", async () => {
  server.switches.failing.set("project", { code: "unavailable", message: "Not now.", retryable: true });
  theirs({ do: "comment-project", id: LANTERN, text: "Heard late." });
  await current();
  await new Promise((over) => setTimeout(over, 50));
  assert.notEqual(page().comments.at(-1)!.text, "Heard late.");
  server.switches.failing.delete("project");
  await until(() => page().comments.at(-1)!.text === "Heard late.", "what came while it could not be read");
  store.forget();
  board().position = 1;
  theirs({ do: "comment-project", id: LANTERN, text: "From the start." });
  store.load(await ask("board", { team_ref: TEAMS.ours }));
  await until(() => page().comments.at(-1)!.text === "From the start.", "the project of the new beginning");
});

test("what changed is asked again when a work item of the project stands otherwise, though the project's row is as it was", async () => {
  const goal = store.shown!.items.find(({ kind, in_project, stands }) => kind === "roadmap" && in_project === LANTERN && stands === "lists")!;
  const close = store.openedSince(LANTERN, "2026-12-01");
  await until(() => !!store.changedSince(LANTERN, "2026-12-01"), "what changed");
  const before = server.asked.get("project-since") ?? 0;
  const next = (change: Partial<Item>): Changes => ({
    you: store.shown!.you, app: "app-test", cursor: "later", position: store.position + 1, items: [{ ...goal, ...change }],
  });
  // Its title is not told there, and how it stands is.
  store.take(next({ title: "In other words" }));
  await new Promise((over) => setTimeout(over, 50));
  assert.equal(server.asked.get("project-since") ?? 0, before);
  store.take(next({ stands: "done" }));
  await until(() => (server.asked.get("project-since") ?? 0) > before, "what changed asked again");
  close();
});

test("a move says where the requirement stands now", () => {
  const says = (place: "top" | "bottom" | { after?: string; before?: string }) => {
    store.act({ do: "place-requirement", id: on(6), place });
    return notices.at(-1)!.text;
  };
  const [second, third] = [2, 3].map((nth) => shown(nth).label);
  assert.deepEqual([says({ before: on(2) }), says({ after: on(3) }), says("top"), says("bottom")], [
    `R6 stands before ${second} now`, `R6 stands after ${third} now`, "R6 stands first now", "R6 stands last now",
  ]);
});
