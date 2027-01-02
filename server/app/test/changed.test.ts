// What a project's page says of what changed, and of what was said for a release, with no page.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { backWords, outWords, askedFor, byDay, changedWords, daysAgo, isDay } from "../src/core/changed.ts";
import { isBare, isOver, lineWords } from "../src/core/lines.ts";
import { dayOf, labelOf } from "../src/core/project.ts";
import type { Changed, DecisionLine, Project } from "../src/shapes.ts";
import { inEachZone } from "./when.ts";

const project = JSON.parse(await readFile(new URL("project.json", import.meta.url), "utf8")) as Project;
const [first] = project.requirements;
const [out, next] = project.releases;
const item = { id: "00000000000000c1", number: 77, title: "A note is lost", stands: "done" as const };
const by = { by: "sam@example.com" };

test("everything that can change is a sentence, and what this app does not know is left out", () => {
  const says = (one: Partial<Changed>) => changedWords(project, { at: "2026-12-20T10:00:00Z", ...by, ...one } as Changed)?.says;
  const requirement = first!.id;
  assert.equal(says({ what: "marked", requirement, is: "in_part" }), `${first!.label} was said to hold in part`);
  assert.equal(says({ what: "demanded", requirement, is: "new" }), `${first!.label} is new`);
  assert.equal(says({ what: "demanded", requirement }), `${first!.label} asks for something else`);
  assert.equal(says({ what: "ended", item }), "77 is done");
  assert.equal(says({ what: "ended", item: { ...item, stands: "ended" } }), "77 ended");
  assert.equal(says({ what: "put_off", item }), "77 was put off");
  assert.equal(says({ what: "slipped", item, release: out!.id }), "77 did not go out in desktop 1.4");
  assert.equal(says({ what: "slipped", item, release: next!.id }), "77 is not to go out in desktop 1.5 any more");
  assert.equal(says({ what: "published", release: out!.id }), "desktop 1.4 came out");
  assert.equal(says({ what: "not_out", release: next!.id }), "desktop 1.5 is not out any more");
  assert.deepEqual([[5, 8], [1, 1], [5, 0], [1, 0], [0, 8], [0, 1], [0, 0]].map(([went, left]) => outWords({ went: went!, left: left! })), [
    "5 work items went out with it, and 8 did not", "1 work item went out with it, and 1 did not", "5 work items went out with it", "1 work item went out with it",
    "8 work items did not go out with it", "1 work item did not go out with it", "",
  ]);
  assert.equal(says({ what: "ended", item: { ...item, key: "FERRY-77" } }), "FERRY-77 is done");
  assert.equal(says({ what: "broken", item, requirement }), `77 breaks ${first!.label}`);
  assert.equal(says({ what: "marked", is: "same", requirement }), `${first!.label} was said to be still so`);
  assert.equal(says({ what: "marked", is: "taken_back", requirement }), `${first!.label} had an answer taken back`);
  assert.deepEqual(changedWords(project, { what: "in_doubt", is: "put_off", item, requirement, at: "2026-12-24T09:00:00Z", ...by }), { says: `${first!.label} is in doubt`, title: `after 77 “${item.title}” was put off` });
  const with2 = { ...project, requirements: [{ ...first!, replaces: project.requirements[1]!.id }, ...project.requirements.slice(1)] };
  assert.equal(changedWords(with2, { what: "demanded", is: "new", requirement, at: "2026-12-20T10:00:00Z", ...by })!.says, `${first!.label} is new, in the place of ${project.requirements[1]!.label}`);
  assert.equal(says({ what: "commented", requirement }), `${first!.label} has a new comment`);
  assert.equal(says({ what: "of tomorrow" as "broken" }), undefined);
  for (const what of ["marked", "demanded", "ended", "put_off", "slipped", "published", "not_out", "broken", "in_doubt"] as const) assert.doesNotMatch(says({ what })!, /undefined|null/);
});

test("a release that was taken back says what became of its work", () => {
  const as = (...all: [stands: string, state: string, kind?: string, shipped?: true][]) => {
    const had = all.map(([stands, state, kind, shipped], nth) => ({ id: `w${nth}`, number: nth, title: "", stands, state, kind, shipped }));
    return backWords({ byId: new Map(had.map((one) => [one.id, one])), lists: [{ key: "done", name: "Finished" }], finished_list: "done" } as unknown as Parameters<typeof backWords>[0], { had_carried: had.map(({ id }) => id) } as unknown as Parameters<typeof backWords>[1]);
  };
  const [open, back, over] = [["lists", "open"], ["done", "open"], ["done", "done"]] as [string, string][];
  assert.equal(as(back!, back!, back!, over!, open!), "3 work items are back in Finished, and 1 stays ended");
  assert.equal(as(back!, over!, over!), "1 work item is back in Finished, and 2 stay ended");
  assert.equal(as(over!), "1 work item stays ended");
  assert.equal(as(open!), "");
  // A roadmap item that went out with its work is none of it.
  assert.equal(as(back!, ["done", "done", "roadmap"]), "1 work item is back in Finished");
  // What went out in another release since is not back.
  assert.equal(as(back!, ["done", "open", "", true]), "1 work item is back in Finished");
  assert.equal(as(["done", "open", "", true]), "");
});

test("a day is the reader's own, on both sides of UTC and where a clock changes", () => {
  assert.deepEqual([isDay("2026-12-01"), isDay("2026-02-30"), isDay("2099-01-01"), isDay("yesterday"), isDay(7)], [true, false, false, false, false]);
  const zone = process.env.TZ;
  try {
    // The first moment of the day there, and the last before it. In Santiago that day begins at one o'clock.
    const days = [
      ["UTC", "2026-12-18", "2026-12-18T00:00:00Z", "2026-12-17"], ["Pacific/Auckland", "2026-12-18", "2026-12-17T11:00:00Z", "2026-12-16"],
      ["America/Los_Angeles", "2026-12-18", "2026-12-18T08:00:00Z", "2026-12-17"], ["America/Santiago", "2026-09-06", "2026-09-06T04:00:00Z", "2026-09-05"],
    ] as const;
    for (const [there, day, begins, asks] of days) {
      process.env.TZ = there;
      assert.equal(askedFor(day), asks, there);
      const marked = (at: number): Changed => ({ what: "marked", requirement: first!.id, is: "holds", at: new Date(at).toISOString(), ...by });
      const start = Date.parse(begins);
      assert.deepEqual(byDay({ ...project, history: [] }, [marked(start), marked(start - 1000)], day).map(({ day, changed }) => [day, changed.length]), [[day, 1]], there);
      assert.equal(daysAgo(1, new Date(start)), daysAgo(0, new Date(start - 1000)), there);
    }
  } finally {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  }
});

inEachZone(test, "a release that says a day alone came out on that day everywhere, and the days are in order", () => {
  // It was written down later than it came out.
  const release = { ...out!, published: "2026-12-18" };
  const with14 = { ...project, releases: [release] };
  const late: Changed = { what: "marked", requirement: first!.id, is: "holds", at: new Date(2026, 11, 19, 0, 10).toISOString(), ...by };
  const published: Changed = { what: "published", release: release.id, at: "2026-12-20T12:00:00Z", ...by };
  assert.deepEqual(byDay(with14, [published, late], "2026-12-01").map(({ day, changed }) => [day, changed[0]!.what]), [["2026-12-19", "marked"], ["2026-12-18", "published"]]);
});

inEachZone(test, "a demand that put a mark in doubt is told once, and one that did not is told as what it is", () => {
  const at = new Date(2026, 11, 19, 9).toISOString();
  const demanded: Changed = { what: "demanded", requirement: first!.id, at, ...by };
  const doubt: Changed = { what: "in_doubt", is: "demand", requirement: first!.id, at, ...by };
  const told = (...changed: Changed[]) => byDay(project, changed, "2026-12-01").flatMap(({ changed }) => changed.map(({ what }) => what));
  assert.deepEqual([told(demanded, doubt), told(demanded), told(demanded, { ...doubt, is: "put_off" })], [["in_doubt"], ["demanded"], ["demanded", "in_doubt"]]);
  // It keeps the decision that the demand follows from.
  const line = { in: "projects/1", version: "0000000a", kind: "decision" as const, at, given_by: "Kim", reads: "stands" };
  assert.deepEqual(byDay(project, [{ ...demanded, line }, doubt], "2026-12-01").flatMap(({ changed }) => changed.map((one) => "line" in one && one.line)), [line]);
});

inEachZone(test, "a decision is told with what was chosen and what it is on, once, and never as a change of wording", () => {
  const at = new Date(2026, 11, 19, 9).toISOString();
  const line = { in: `requirements/${first!.id}`, version: "0000000a", kind: "decision" as const, question: "Which colour?", chosen: ["Teal"], given_by: "Kim", given: "2026-12-17", reads: "stands", at };
  const words = (one: Partial<Changed>) => changedWords(project, { what: "decided", is: "decision", decision: line.version, line, at, ...by, ...one });
  assert.deepEqual(words({ requirement: first!.id }), { says: `“Teal” was decided on ${first!.label}`, title: "Which colour?" });
  assert.equal(words({ item })!.says, "“Teal” was decided on 77");
  assert.equal(words({})!.says, "“Teal” was decided on the project");
  assert.equal(words({ is: "answer", line: { ...line, chosen: [], answer: "Blue,\nor green." } })!.says, "“Blue, or green.” was answered on the project");
  assert.equal(words({ is: "withdrawn" })!.says, "A question on the project was withdrawn");
  assert.equal(words({ is: "ended" })!.says, "A question on the project was closed without an answer");
  assert.equal(words({ is: "ended", line: { ...line, kind: "ended", how: "default" } })!.says, "Nobody answered a question on the project, and what was recommended was done");
  assert.deepEqual(words({ is: "taken_back", requirement: first!.id }), { says: `What was decided on ${first!.label} was taken back`, title: "Which colour?" });
  // A question whose withdrawal was taken back had nothing decided.
  assert.equal(words({ is: "taken_back", line: { ...line, kind: "taken_back", took: "withdrawn" } })!.says, "A question on the project is asked again");
  assert.equal(words({ is: "taken_back", line: { ...line, kind: "taken_back", took: "answer" } })!.says, "What was decided on the project was taken back");
  // From a server that sends no line of it.
  const { line: _, ...bare } = { what: "decided" as const, is: "decision" as const, line, item, at, ...by };
  assert.deepEqual(changedWords(project, bare), { says: "Something was decided on 77", title: item.title });
  // On the project it stands among the comments too, and is told from there only when the server does not tell of it.
  const said = (version: string, kind: "question" | "decision" | "taken_back") => ({ at, ...by, text: "", decision: { version, kind, question: "Which colour?", ...(kind === "decision" && { answer: "Teal", given_by: "Kim" }) } });
  const told = byDay({ ...project, comments: [said("0000000a", "decision"), said("0000000b", "question"), said("0000000c", "taken_back")] }, [{ what: "decided", is: "decision", decision: line.version, line, at, ...by }], "2026-12-01");
  assert.deepEqual(told.flatMap(({ changed }) => changed.map(({ what }) => what)).sort(), ["commented", "decided"]);
  // Whom a question asks is called as the page calls whose word something is.
  const asks = { at, ...by, text: "", decision: { version: "0000000d", kind: "question" as const, question: "Which colour?", of: "Kim", of_id: "00000000000000c1" } };
  const [day] = byDay({ ...project, comments: [asks] }, [], "2026-12-01", 0, (name, id) => `${name} (${id})`);
  assert.match((day!.changed[0] as { says: string }).says, /Asked Kim \(00000000000000c1\)/);
});

inEachZone(test, "the comments of one day on a requirement are one line, and those of another day another", () => {
  const [one, two] = project.requirements.map(({ id }) => id);
  const said = (day: number, hour: number, requirement: string, by: string): Changed => ({ what: "commented", requirement, at: new Date(2026, 11, day, hour).toISOString(), by });
  const days = byDay(project, [said(19, 9, one!, "kim"), said(19, 10, one!, "pat"), said(19, 11, two!, "kim"), said(19, 12, one!, "kim"), said(18, 9, one!, "kim")], "2026-12-01");
  const [first, second] = [labelOf(project.requirements[0]!), labelOf(project.requirements[1]!)];
  assert.deepEqual(days.map(({ changed }) => changed.map((one) => [changedWords(project, one)!.says, "all_by" in one ? one.all_by?.map(({ by }) => by) : one.by])), [
    [[`${first} has 3 new comments`, ["kim", "pat", "kim"]], [`${second} has a new comment`, "kim"]],
    [[`${first} has a new comment`, "kim"]],
  ]);
});

inEachZone(test, "whose word a decision is and of which day, and what a question waits for", () => {
  const line = { in: "projects/1", version: "0000000a", kind: "decision" as const, at: "2026-12-19T09:00:00Z", given_by: "kim@example.com", given: "2026-12-17", reads: "stands" };
  const says = (one: Partial<DecisionLine>) => lineWords({ ...line, ...one }, (who) => who.split("@")[0]!);
  const day = dayOf("2026-12-17");
  assert.equal(says({}), `Decided by kim on ${day}`);
  assert.equal(says({ reads: "replaced" }), `Replaced since; decided by kim on ${day}`);
  assert.equal(says({ reads: "taken_back" }), `Taken back; decided by kim on ${day}`);
  const { given_by: _, ...nobody } = line;
  assert.equal(lineWords({ ...nobody, by_session: true }, String), `Decided by a session on ${day}`);
  assert.equal(says({ kind: "question", reads: "open", of: "sam@example.com" }), "Asked of sam");
  assert.equal(says({ kind: "question", reads: "open" }), "Waits for an answer");
  assert.equal(says({ kind: "question", reads: "answered" }), `Decided by kim on ${day}`);
  assert.equal(says({ kind: "question", reads: "apart" }), "Settled in ways that are not alike: it is asked again");
  assert.equal(says({ kind: "question", reads: "withdrawn" }), "The question was withdrawn");
  assert.equal(says({ reads: "settled" }), `Answered again since; decided by kim on ${day}`);
  assert.equal(says({ reads: "apart" }), `Decided by kim on ${day}, and something else apart from it`);
  // One that nobody answered in time has come to something, and one that is needed no longer has not.
  const ended = { kind: "question", reads: "ended", given_by: "" } as const;
  assert.equal(says({ ...ended, how: "default", answer: "Square" }), `Nobody answered; what was recommended was done on ${dayOf(line.at)}`);
  assert.equal(says({ ...ended, how: "default" }), `Nobody answered; what was recommended was done on ${dayOf(line.at)}`);
  assert.equal(says({ ...ended, how: "not_needed" }), "Closed without an answer");
  // The reason why one was closed is no outcome.
  const bare = (one: Partial<DecisionLine>) => isBare({ ...line, ...one });
  assert.deepEqual([bare({ ...ended, how: "not_needed", answer: "The form is gone." }), bare({ kind: "question", reads: "open" }), bare({ ...ended, how: "default" }), bare({ kind: "question", reads: "answered" })], [true, true, false, false]);
  const over = (one: Partial<DecisionLine>) => isOver({ ...line, ...one });
  assert.deepEqual([over({ ...ended, how: "default", answer: "Square" }), over({ ...ended, how: "not_needed" }), over({ reads: "settled" }), over({ reads: "apart" }), over({})], [false, true, true, false, false]);
});

inEachZone(test, "work that was put off is told once with the releases it left by that, and what it left by itself is told as that", () => {
  const at = new Date(2026, 11, 19, 9).toISOString();
  const later = new Date(2026, 11, 19, 10).toISOString();
  const tell = (...changed: Partial<Changed>[]) =>
    byDay({ ...project, comments: [] }, changed.map((one) => ({ at, item, ...by, ...one }) as Changed), "2026-12-01").flatMap(({ changed }) => changed.map((one) => changedWords(project, one)!.says));
  const left = { what: "slipped", release: next!.id } as const;
  assert.deepEqual(tell({ what: "put_off" }, { ...left, at: later }), ["77 was put off, and is not to go out in desktop 1.5"]);
  const dropped = { ...item, stands: "dropped" as const };
  assert.deepEqual(tell({ what: "ended", item: dropped }, { ...left, item: dropped }), ["77 was dropped, and is not to go out in desktop 1.5"]);
  // They are named as the page has them, in whatever order they come.
  const third = { ...next!, id: "00000000000000f9", name: "1.6" };
  const both = { ...project, comments: [], releases: [...project.releases, third] };
  for (const order of [[next!.id, third.id], [third.id, next!.id]]) {
    const changed = [{ what: "put_off", item, at, ...by }, ...order.map((release) => ({ what: "slipped", item, release, at, ...by }))] as Changed[];
    assert.deepEqual(byDay(both, changed, "2026-12-01").flatMap(({ changed }) => changed.map((one) => changedWords(both, one)!.says)), ["77 was put off, and is not to go out in desktop 1.5 and desktop 1.6"]);
  }
  // It did not go out in one that is out, another item left, it is done, or it was another day.
  assert.equal(tell({ what: "put_off" }, { ...left, release: out!.id }).length, 2);
  assert.equal(tell({ what: "put_off" }, { ...left, item: { ...item, id: "00000000000000c2" } }).length, 2);
  assert.equal(tell({ what: "ended" }, left).length, 2);
  assert.equal(tell({ what: "put_off" }, { ...left, at: new Date(2026, 11, 20, 9).toISOString() }).length, 2);
});

inEachZone(test, "a comment on the project and what became of its texts stand among what changed, each once", () => {
  const at = (hour: number) => new Date(2026, 11, 19, hour).toISOString();
  const own = {
    ...project,
    comments: [{ at: at(9), ...by, text: "Ruled." }, { at: "2026-11-01T09:00:00Z", ...by, text: "Long ago." }],
    history: [{ at: at(8), ...by, what: "created" }, { at: at(11), ...by, what: "renamed; what is out of scope changed" }],
  };
  const of = (is: string, hour: number) => ({ what: "project", is, at: at(hour), ...by }) as Changed;
  const marked: Changed = { what: "marked", is: "holds", requirement: first!.id, at: at(10), ...by };
  const told = byDay(own, [of("out_of_scope", 12), of("renamed", 11), marked, of("new", 8), of("of tomorrow", 7)], "2026-12-01").flatMap(({ changed }) => changed.map((one) => changedWords(own, one)!.says));
  assert.deepEqual(told, ["What it is not to do was changed", "It has another name", `${first!.label} was said to hold`, "Ruled.", "The project was added"]);
  // Where the server had more, what is older than what it sent would hide that something is missing between.
  assert.equal(byDay(own, [marked], "2026-12-01", 3).flatMap(({ changed }) => changed).length, 1);
});
