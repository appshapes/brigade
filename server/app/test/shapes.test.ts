// The examples and the types of `src/shapes.ts` say the same: each example is handed to the compiler as if it were
// written in the source, so a member that is missing, one too many and a word that is none are all errors.

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import type { Requests, TrialName, TrialsAnswer } from "../src/shapes.ts";
import { TRIALS } from "../standin/server.ts";

const app = join(import.meta.dirname, "..");

interface Read {
  shows: string;
  request: string;
  asks: unknown;
  answers: unknown;
}

async function examples(): Promise<[file: string, Read][]> {
  const names = (await readdir(join(app, "examples"))).filter((name) => name !== "files.json");
  const read = async (name: string) =>
    (JSON.parse(await readFile(join(app, "examples", name), "utf8")) as Read[]).map((one): [string, Read] => [name, one]);
  return (await Promise.all(names.map(read))).flat();
}

/** What the compiler says of values, each held to the type of its request. */
async function compiled(values: Read[]): Promise<string> {
  const dir = await mkdtemp(join(app, "node_modules", ".shapes-"));
  const lines = values.map(({ request, asks, answers }, at) => {
    const value = JSON.stringify({ request, asks, answers });
    return `export const e${at}: Example<${JSON.stringify(request)}> = ${value};`;
  });
  await writeFile(join(dir, "held.ts"), [`import type { Example } from "../../src/shapes.ts";`, ...lines].join("\n"));
  await writeFile(join(dir, "tsconfig.json"), JSON.stringify({ extends: "../../tsconfig.json", include: ["held.ts"] }));
  const said = await new Promise<string>((said) => {
    execFile(process.execPath, [join(app, "node_modules/typescript/bin/tsc"), "-p", dir], (_, out, error) =>
      said(out + error),
    );
  });
  await rm(dir, { recursive: true });
  return said;
}

test("every example is what the types say", async () => {
  const all = await examples();
  assert.equal(await compiled(all.map(([, one]) => one)), "");
});

test("a member too many, one missing and a word that is none are found", async () => {
  const [, board] = (await examples()).find(([, one]) => one.request === "board")!;
  const planted = (change: (result: any) => void) => {
    const one = structuredClone(board) as any;
    change(one.answers.result);
    return one as Read;
  };
  const said = await compiled([
    planted((result) => (result.items[0].colour = "red")),
    planted((result) => delete result.items[0].number),
    planted((result) => (result.items[0].kind = "epic")),
  ]);
  for (const line of [2, 3, 4]) assert.match(said, new RegExp(`held\\.ts\\(${line},`));
});

test("every request has an example, and every act", async () => {
  const requests: Record<keyof Requests, true> = {
    board: true, item: true, changes: true, search: true, act: true, file: true, project: true, "project-since": true, written: true, look: true, requirement: true, release: true, texts: true, me: true, owner: true, "owners-seen": true, star: true, picture: true, trials: true, trial: true, "from-trello": true, "from-jira": true, bring: true, followed: true, "leave-there": true, "let-go": true, pause: true, "take-back": true, "write-back": true, "may-write": true, "new-work": true, "new-work-there": true, "files-come": true, "who-is": true, "bring-archived": true, "follow-copies": true, "put-away": true, "note-away": true, "sign-out": true, people: true,
    invite: true, withdraw: true, remove: true, "name-person": true, "describe-person": true, "join-persons": true, "part-installation": true, "confirm-list": true, fault: true,
  };
  const all = (await examples()).map(([, one]) => one);
  assert.deepEqual(new Set(all.map((one) => one.request)), new Set(Object.keys(requests)));
  const acts = [
    "add", "edit", "move", "assign", "tag", "urgent", "onto", "comment", "files", "state", "waits", "put", "order", "lists", "rename-list",
    "hide-list", "unhide-list", "add-project", "rename-project", "edit-project", "drop-project", "comment-project", "add-requirement",
    "edit-requirement", "mark-requirement", "same-requirement", "take-back-mark", "place-requirement", "comment-requirement", "in-project", "serves", "breaks",
    "add-decision", "answer-decision", "withdraw-decision", "take-back-decision",
  ];
  const shown = all.filter((one) => one.request === "act").map((one) => (one.asks as any).act.do);
  assert.deepEqual(new Set(shown), new Set(acts));
});

test("the features in trial are the server's", async () => {
  // The compiler holds this to the names that the app has, and a test of the server holds the example to its own list.
  const names: Record<TrialName, true> = { timeline: true, trello: true, jira: true, files: true };
  const [, one] = (await examples()).findLast(([, one]) => one.request === "trials")!;
  const theirs = (one.answers as { result: TrialsAnswer }).result.trials;
  assert.deepEqual(theirs.map(({ name }) => name), Object.keys(names));
  assert.deepEqual(TRIALS, theirs.map(({ name, title, says, whole }) => ({ name, title, says, ...(whole && { whole }) })));
});
