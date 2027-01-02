// What is different here of a Jira space, in the words of the designer's sixth sheet and of their comment on work item 833.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { differs, howMuch } from "../src/core/differs.ts";
import type { BoardThere, LeftThere, SpaceThere } from "../src/shapes.ts";

const none: SpaceThere = { key: "", releases_are: "epics", releases: 0, epics: 0, above: 0, above_types: [], subtasks: 0, types: [], finished: 0, lost: 0, for_some: 0, hidden: 0, rows: [], more_fields: 0 };
const space = (uses: string[] = []): BoardThere => ({ id: "1", name: "Ferry app", comes: true, uses }) as unknown as BoardThere;
const said = (there: Partial<Parameters<typeof differs>[0]>, { left = [], uses, from }: { left?: Partial<LeftThere>[]; uses?: string[]; from?: number } = {}) =>
  differs({ ...none, ...there }, { boards: [space(uses)], left: left.map((one) => ({ why: "password", board: "Ferry app", count: 1, ...one })), ...(from && { numbers_from: from }) }, "Done").map(({ what, then }) => `${what} ${then}`);

test("each line on a space is the one on the designer's sheet", () => {
  const there: SpaceThere = {
    key: "FERRY-41", releases_are: "epics", releases: 5, epics: 2, above: 2, above_types: ["Initiative"], subtasks: 3, types: ["Bug", "Story", "Task"],
    finished: 20, lost: 6, for_some: 1, hidden: 3, rows: ["due", "priority", "linked", "reported_by"], more_fields: 6,
  };
  const left = [{ title: "Test shop login" }, { why: "comments_for_some", count: 4 }, { why: "comments_for_some", count: 5 }, { why: "comments_no_person", count: 12 }] as const;
  assert.deepEqual(said(there, { left: [...left], uses: ["sprints", "estimates", "components", "web links"], from: 10001 }), [
    "The keys stay. FERRY-41 is called that here too. Work that is made here is numbered from 10001 on.",
    "5 epics come as releases, each with its work. 2 more have no open work and stay in Jira. This space has a project of its own here.",
    "2 work items above the epics, of the type “Initiative”, stay in Jira.",
    "3 subtasks come as work items, and each says what it is part of.",
    "The type, such as Bug or Story, is a tag here.",
    "What is finished stands in Done for 14 days, or until its epic is out, and then ends here. 20 work items would have ended here by now, and stay in Jira. Once the space is here, you can bring them too.",
    "One work item with a password. “Test shop login” comes, and what looks like a password in it stays in Jira.",
    "6 texts with colours, panels or layouts come as plain text. In Jira they stay as they are, and a change made here does not go there.",
    "9 comments and up to 4 work items that only some may read stay in Jira. It can be fewer work items: for a while, Jira also counts those that were moved to another space. There can also be comments that Jira does not show to Brigade, and we cannot count those.",
    "12 comments by programs and closed accounts stay in Jira. A comment comes here when it is by a person with an active account.",
    "Due dates, priorities, links to other work items and reporters stand small under the text.",
    "With no place here: sprints, estimates, components, web links and 6 more fields. All of that stays in Jira.",
  ]);
});

test("where versions are the releases, the lines say so, and one of each reads as one", () => {
  const one: Partial<SpaceThere> = { releases_are: "versions", releases: 1, epics: 1, above: 1, above_types: ["Initiative", "Theme"], subtasks: 1, types: ["Task"], finished: 1, lost: 1, hidden: 1, rows: ["priority"], more_fields: 1 };
  assert.deepEqual(said(one, { left: [{ why: "comments_no_person" }] }), [
    "One version comes as a release, with its work. The name of an epic stays on its work as a tag. This space has a project of its own here.",
    "One work item above the epics, of the types “Initiative” and “Theme”, stays in Jira.",
    "One subtask comes as a work item, and says what it is part of.",
    "The type, such as Task, is a tag here.",
    "What is finished stands in Done until its version is out, and for 14 days where there is no version to wait for. Then it ends here. One work item would have ended here by now, and stays in Jira. Once the space is here, you can bring it too.",
    "One text with colours, panels or layouts comes as plain text. In Jira it stays as it is, and a change made here does not go there.",
    "Up to 1 work item that only some may read stays in Jira. It can be fewer work items: for a while, Jira also counts those that were moved to another space. There can also be comments that Jira does not show to Brigade, and we cannot count those.",
    "One comment by a program or a closed account stays in Jira. A comment comes here when it is by a person with an active account.",
    "Priorities stand small under the text.",
    "With no place here: 1 more field. All of that stays in Jira.",
  ]);
  // Where a project here has the space's name already, the line says what this one is called.
  const called = { project: "Ferry app (Jira)" };
  assert.equal(said({ ...one, ...called })[0], "One version comes as a release, with its work. The name of an epic stays on its work as a tag. This space has a project of its own here, called “Ferry app (Jira)”.");
  assert.equal(said(called)[0], "This space has a project of its own here, called “Ferry app (Jira)”.");
  assert.deepEqual(said({}), ["This space has a project of its own here.", "What is finished stands in Done for 14 days, or until its epic is out, and then ends here."]);
  assert.equal(said({ epics: 1 })[0], "One epic has no open work and stays in Jira. This space has a project of its own here.");
});

test("finished work that ends at once is said apart from what stands for a while", () => {
  const ends = (...dropped: boolean[]) => ({ ends: dropped.map((is_dropped, nth) => ({ id: String(nth), name: `End ${nth}`, is_dropped })) });
  const last = (there: Parameters<typeof said>[0]) => said(there).at(-1);
  const still = " 2 work items would have ended here by now, and stay in Jira. Once the space is here, you can bring them too.";
  assert.equal(last({ finished: 2, ...ends(true, true) }), `What is finished ends here at once, as dropped.${still}`);
  assert.equal(last({ finished: 2, ...ends(false, true) }), `What is finished stands in Done for 14 days, or until its epic is out, and then ends here. What is dropped here ends at once.${still}`);
  assert.equal(last({ releases_are: "versions", ...ends(false, true) }), "What is finished stands in Done until its version is out, and for 14 days where there is no version to wait for. Then it ends here. What is dropped here ends at once.");
  assert.equal(last(ends(false, false)), last({}));
});

test("only where Brigade cannot write it is said that it only reads", () => {
  const last = (only_reads: boolean) => differs({ ...none, only_reads }, { boards: [space()], left: [] }, "Done").at(-1)!.what;
  assert.equal(last(true), "Brigade may only read there.");
  assert.equal(last(false), "What is finished");
});

test("how much of a space would come is said with what its releases are there", () => {
  assert.equal(howMuch({ releases: 5, releases_are: "epics" }, 22, 0), "22 work items and 5 epics. None of them is here yet.");
  assert.equal(howMuch({ releases: 1, releases_are: "versions" }, 1, 0), "One work item and one version. None of them is here yet.");
  assert.equal(howMuch({ releases: 0, releases_are: "epics" }, 1, 0), "One work item. It is not here yet.");
  assert.equal(howMuch({ releases: 0, releases_are: "epics" }, 1, 1), "One work item. The work item is here already.");
  assert.equal(howMuch({ releases: 2, releases_are: "epics" }, 22, 3), "22 work items and 2 epics. 3 of the work items are here already.");
  assert.equal(howMuch({ releases: 2, releases_are: "epics" }, 22, 22), "22 work items and 2 epics. All the work items are here already.");
});

// What the server counts in the made-up spaces of its own tests.
const ofServer = async (name: string) => {
  const { there, boards, left } = JSON.parse(await readFile(join(import.meta.dirname, `../../crates/brigade-connect/testdata/spaces/${name}/differs.json`), "utf8")) as { there: SpaceThere; boards: BoardThere[]; left: LeftThere[] };
  return differs(there, { boards, left }, "Done").map(({ what, then }) => `${what} ${then}`);
};

test("a space with finished work, epics and a subtask says nothing of hidden work where nothing is hidden", async () => {
  assert.deepEqual(await ofServer("epics"), [
    "The keys stay. PIER-13 is called that here too.",
    "2 epics come as releases, each with its work. 2 more have no open work and stay in Jira. This space has a project of its own here.",
    "One subtask comes as a work item, and says what it is part of.",
    "The type, such as Story or Subtask, is a tag here.",
    "What is finished stands in Done for 14 days, or until its epic is out, and then ends here. One work item would have ended here by now, and stays in Jira. Once the space is here, you can bring it too.",
    "Priorities stand small under the text.",
    "With no place here: web links. All of that stays in Jira.",
  ]);
});

test("a space with one hidden issue says up to 1, and one with both says both", async () => {
  const hides = (said: string[]) => said.filter((line) => line.includes("only some may read"));
  const rest = " It can be fewer work items: for a while, Jira also counts those that were moved to another space. There can also be comments that Jira does not show to Brigade, and we cannot count those.";
  assert.deepEqual(hides(await ofServer("one-hidden")), [`Up to 1 work item that only some may read stays in Jira.${rest}`]);
  assert.match(hides(await ofServer("versions")).join(), /up to 5 work items that only some may read stay in Jira\./i);
});

test("what any tool can leave behind is said in Jira's words too", async () => {
  const said = await ofServer("versions");
  for (const line of [
    "One work item of Tomas Reed is nobody’s here, because that person does not come along.",
    "2 labels too many. QUAY-6 has more than a work item can. They stay in Jira.",
    "Files stay in Jira. A work item that has some says so, with a link.",
    "One comment that Brigade wrote there. It stays in Jira.",
  ]) assert.ok(said.includes(line), line);
  assert.deepEqual(said.filter((line) => /\bcards?\b|on Jira/i.test(line)), []);
});

test("a picture in a text is its name, and the file is beside it where files come", () => {
  const says = (files?: Parameters<typeof differs>[3]) => differs({ ...none, has_pictures: true }, { boards: [space()], left: [] }, "Done", files).map(({ what, then }) => `${what} ${then}`);
  assert.ok(says({ noPerson: 0, forSome: 0 }).includes("Pictures in a text stand there by their names, and are among the files of the work item."));
  assert.ok(says().includes("Pictures in a text stand there by their names, and stay in Jira."));
});
