// What a project's page says in words, from the rows of a made-up project.

import assert from "node:assert/strict";
import { test } from "node:test";
import { beforeIt, causeWords, dayOf, isToAnswer, listed, projectAfter, promised, released, releaseName, saidWith, sinceWords, toConfirm, toConfirmTogether, underHeadings } from "../src/core/project.ts";
import type { Cause, Mark, Project, Requirement } from "../src/shapes.ts";
import lantern from "./project.json" with { type: "json" };
import { inEachZone } from "./when.ts";

const project = lantern as unknown as Project;
const [note, search, members] = project.requirements as [Requirement, Requirement, Requirement];

test("a requirement stands under its heading, in its place", () => {
  const all = underHeadings([...project.requirements].reverse());
  assert.deepEqual(all.map(({ heading, requirements }) => [heading, requirements.map(({ label }) => label).join()]), [["Notes", "R1,R2"], ["Members", "AUTH-3"], ["", "R4"]]);
});

inEachZone(test, "since when a mark is true", () => {
  const since = (since: NonNullable<Mark["since"]>) => sinceWords(project, { ...note.mark!, since });
  assert.equal(sinceWords(project, note.mark!), "since desktop 1.4");
  assert.equal(since({ date: "2026-12-13" }), `since ${dayOf("2026-12-13")}`);
  assert.equal(since({ before: true }), "since before this was kept");
  assert.equal(since({ releases: ["00000000000000f1", "00000000000000f2"] }), "since desktop 1.4 and desktop 1.5");
  assert.equal(since({ releases: ["00000000000000ff"] }), "since a release the board no longer has");
  const { since: _, ...saidNow } = note.mark!;
  assert.equal(sinceWords(project, saidNow), `since ${dayOf(saidNow.at)}`);
  // A day is that day wherever it is read.
  assert.match(dayOf("2026-12-13"), /13/);
});

test("what was said for a release is asked for once that is out, and never before", () => {
  assert.deepEqual([toConfirm(project, search).length, promised(project, search).length, isToAnswer(project, search)], [0, 1, false]);
  const with15 = (more: object) => ({ ...project, releases: project.releases.map((one) => (one.name === "1.5" ? { ...one, ...more } : one)) });
  const out = with15({ published: "2026-12-22" });
  assert.deepEqual([toConfirm(out, search).length, promised(out, search).length, isToAnswer(out, search)], [1, 1, true]);
  const dropped = with15({ dropped: true });
  assert.deepEqual([toConfirm(dropped, search).length, promised(dropped, search).length], [0, 0]);
  assert.deepEqual([isToAnswer(project, note), isToAnswer(project, members)], [true, false]);
});

test("every cause of a doubt is a sentence, and one the app does not know is too", () => {
  const item = note.doubt!.after[0]!.item!;
  const say = (cause: string, more: Partial<Cause> = {}) => causeWords(project, { cause, at: "2026-12-20T10:00:00Z", by: "sam@example.com", ...more });
  assert.equal(causeWords(project, note.doubt!.after[0]!), "77 “A note is lost when two machines write it” was said to break it");
  assert.equal(say("released", { release: "00000000000000f1" }), "desktop 1.4 came out");
  assert.equal(say("release_dropped", { release: "00000000000000f2" }), "desktop 1.5 was dropped");
  assert.equal(say("slipped", { item, release: "00000000000000f2" }), "77 “A note is lost when two machines write it” left desktop 1.5");
  assert.match(say("ended", { item: { ...note.doubt!.after[0]!.item!, stands: "done" } }), /” was done$/);
  assert.match(say("ended", { item: { ...note.doubt!.after[0]!.item!, stands: "ended" } }), /” ended$/, "nobody said how, and nobody dropped it");
  for (const cause of ["demand", "ended", "put_off", "dropped", "opened_again", "slipped", "breaks", "released", "release_dropped", "unlinked", "of tomorrow"]) {
    for (const more of [{}, { item }]) assert.doesNotMatch(say(cause, more), /undefined|null/);
  }
});

test("what is out and what is next, for each line of releases", () => {
  const names = (project: Project) => Object.values(released(project)).map((all) => all.map(releaseName).join());
  assert.deepEqual(names(project), ["desktop 1.4", "desktop 1.5"]);
  const more = [{ id: "f0", line: "desktop", name: "1.3", published: "2026-12-13T08:00:00Z" }, { id: "f3", name: "server 2", published: "2026-01-01" }, { id: "f4", line: "desktop", name: "1.6", dropped: true }];
  assert.deepEqual(names({ ...project, releases: [...more, ...project.releases] }), ["desktop 1.4,server 2", "desktop 1.5"]);
  // The lines ended: a release on no line came out after the last of every line, so it alone is what is out.
  const one = [{ id: "f5", name: "2.0", published: "2027-01-01T08:00:00Z" }, { id: "f6", name: "2.1" }];
  assert.deepEqual(names({ ...project, releases: [...more, { id: "f1", line: "desktop", name: "1.4", published: "2026-12-14" }, ...one] }), ["2.0", "2.1"]);
  // A line that has a release to come has not ended, whichever came out last.
  assert.deepEqual(names({ ...project, releases: [{ id: "f7", line: "beta", name: "2.0b1", published: "2026-12-14" }, { id: "f8", line: "beta", name: "2.0b2" }, one[0]!] }), ["beta 2.0b1,2.0", "beta 2.0b2"]);
});

test("names in a sentence", () => {
  assert.deepEqual([listed([]), listed(["a"]), listed(["a", "b"]), listed(["a", "b", "c"], true)], ["", "a", "a and b", "a, b or c"]);
});

test("what was said for one release is one question, and says how each was", () => {
  const since = { releases: [project.releases[0]!.id] };
  const mark = (is: Mark["is"]): Mark => ({ version: "1", is, since, at: "2026-12-13T09:00:00Z", by: "sam@example.com" });
  const is: Mark["is"][] = ["holds", "in_part", "holds"];
  const asked = { ...project, requirements: project.requirements.slice(0, 3).map((one, nth) => ({ ...one, label: `R${nth + 1}`, coming: [mark(is[nth]!)] })) };
  const [together, ...others] = toConfirmTogether(asked);
  assert.equal(others.length, 0);
  assert.equal(saidWith(together!.releases.map(releaseName), together!.asked), "R1 and R3 were said to hold with desktop 1.4, and R2 to hold in part");
  const many = Array.from({ length: 9 }, (_, nth) => ({ label: `R${nth + 1}`, mark: mark("holds") }));
  assert.equal(saidWith(["1.4"], many), "R1, R2, R3, R4, R5 and 4 more were said to hold with 1.4");
});

test("what was said for a release and for one that was dropped is not asked, since no answer can name that", () => {
  const [one, two] = project.releases;
  const mark: Mark = { version: "1", is: "holds", since: { releases: [one!.id, two!.id] }, at: "2026-12-13T09:00:00Z", by: "sam@example.com" };
  const asked = { ...project.requirements[0]!, coming: [mark] };
  const as = (...releases: Project["releases"]) => ({ ...project, releases });
  const out = { ...two!, published: "2026-12-20" };
  assert.equal(toConfirm(as(one!, out), asked).length, 1);
  assert.equal(toConfirm(as(one!), asked).length, 0);
  assert.equal(toConfirm(as(one!, { ...out, dropped: true }), asked).length, 0);
});

/** What a page shows of its first requirement once something is said of it, before the board has answered. */
function saidNow(one: Partial<Requirement>, published: string, act: object, at = "2026-12-24T11:00:00Z"): Requirement {
  const { mark: _, coming: __, doubt: ___, ...first } = project.requirements[0]!;
  const on = { ...first, ...one };
  const page = { ...project, releases: [{ ...project.releases[0]!, published }], requirements: [on] };
  return projectAfter(page, { do: "mark-requirement", id: `requirement:${project.id}:${on.id}`, is: "does_not_hold", ...act }, { at, by: "", by_id: undefined, id: undefined, item: undefined }).requirements[0]!;
}
const since = { releases: [project.releases[0]!.id] };
const markOf = (more: Partial<Mark>): Mark => ({ version: "2", is: "holds", at: "2026-12-20T09:00:00Z", by: "sam@example.com", ...more });

test("a mark of a release counts from when that came out, and not over what was said since", () => {
  const one = { reads: "holds" as const, mark: markOf({}), coming: [markOf({ version: "1", since, at: "2026-12-01T09:00:00Z" })] };
  const old = saidNow(one, "2026-12-18", { since });
  assert.deepEqual([old.reads, old.mark!.version, old.coming], ["holds", "2", []]);
  const now = saidNow(one, "2026-12-18", {});
  assert.deepEqual([now.reads, now.coming!.length], ["no_longer", 1]);
  // Said of a day, it counts from that; said of all time before, it is over nothing.
  assert.deepEqual(["2026-12-19", "2026-12-20", "2026-12-24"].map((date) => saidNow(one, "2026-12-18", { since: { date } }).reads), ["holds", "no_longer", "no_longer"]);
  assert.equal(saidNow(one, "2026-12-18", { since: { before: true } }).reads, "holds");
});

test("what is said now counts at once, on the day of a release and with a clock that is behind", () => {
  const today = { reads: "holds" as const, mark: markOf({ since, at: "2026-12-24T10:00:00Z" }) };
  assert.equal(saidNow(today, "2026-12-24", {}).reads, "no_longer");
  assert.equal(saidNow({ reads: "holds", mark: markOf({ at: "2026-12-24T11:00:09Z" }) }, "2026-12-24", {}).reads, "no_longer");
  // The release came out that day, before or after what was said in it: only the board knows.
  assert.equal(saidNow({ reads: "holds", mark: markOf({ at: "2026-12-24T09:00:00Z" }) }, "2026-12-24", { since }).reads, "holds");
  assert.equal(saidNow(today, "2026-12-24", { since }).reads, "no_longer", "of the same release the later one");
});

test("what was wrong has not held, an older time says that it held before, and what is said already stays as it was said", () => {
  const holds = { reads: "holds" as const, mark: markOf({}) };
  assert.equal(saidNow(holds, "2026-12-18", { corrects: "2" }).reads, "not_yet");
  assert.equal(saidNow({ reads: "not_yet", mark: markOf({ is: "does_not_hold" }) }, "2026-12-18", { is: "holds", since }).reads, "no_longer");
  assert.equal(saidNow(holds, "2026-12-18", { is: "holds" }).mark!.version, "2");
  const doubt = { since: "2026-12-21T09:00:00Z", after: [] };
  assert.deepEqual([saidNow({ ...holds, doubt }, "2026-12-18", { is: "holds" }).mark!.version, saidNow({ ...holds, doubt }, "2026-12-18", { is: "holds" }).doubt], ["", undefined]);
  assert.equal(saidNow({ ...holds, reads: "replaced" }, "2026-12-18", {}).reads, "replaced");
});

test("what is not asked for any more is not asked to be confirmed", () => {
  const out = { ...project, releases: [{ ...project.releases[0]!, published: "2026-12-18" }] };
  const asked = (reads: Requirement["reads"]) => toConfirm(out, { ...project.requirements[0]!, reads, coming: [markOf({ since })] }).length;
  assert.deepEqual([asked("not_yet"), asked("dropped"), asked("replaced")], [1, 0, 0]);
});

test("what came out before a release is the last one of its line, and of every line for the first that is on none", () => {
  const all = [
    { id: "1", line: "plugin", name: "0.72", published: "2026-12-19" }, { id: "2", line: "server", name: "0.19", published: "2026-12-28" }, { id: "3", line: "plugin", name: "0.73", published: "2026-12-28T20:00:00Z" },
    { id: "4", name: "0.74", published: "2026-12-30" }, { id: "5", name: "0.74.1", published: "2026-12-30" }, { id: "6", name: "0.75" }, { id: "7", name: "0.74.2", published: "2026-12-31", dropped: true },
  ];
  const before = (id: string): string => beforeIt({ releases: all }, all.find((one) => one.id === id)!).map(({ id }) => id).join();
  assert.deepEqual(["1", "2", "3", "4", "5", "6"].map(before), ["", "", "1", "3,2", "4", "5"]);
  // Three of one day, of which one alone says its hour: their names say which was first, and the board can have them in another order.
  const day = ["0.13.0", "0.12.0", "0.14.0", "0.9.0"].map((name) => ({ id: name, line: "server", name, published: name === "0.14.0" ? "2026-12-27T19:40:59Z" : name === "0.9.0" ? "2026-12-20" : "2026-12-27" }));
  const next = { id: "0.15.0", line: "server", name: "0.15.0" };
  const releases = [...day, next];
  const its = (name: string) => beforeIt({ releases }, releases.find((one) => one.name === name)!).map(({ name }) => name).join();
  assert.deepEqual(["0.12.0", "0.13.0", "0.14.0", "0.15.0"].map(its), ["0.9.0", "0.12.0", "0.13.0", "0.14.0"]);
  assert.deepEqual(released({ releases }).last.map(({ name }) => name), ["0.14.0"]);
});
