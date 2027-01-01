// What comes out next on a project's page, and what came from a tool that gives its work whole keys and its releases epics (work item 832).

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import { cardWords, hasWayThere, startInTool, numbered, releaseThere, rowsOf, textOf } from "../src/core/elsewhere.ts";
import { toolSaid } from "../src/core/in-step.ts";
import { comingOf, dayOf, nextOf } from "../src/core/project.ts";
import { hasWords } from "../src/core/view.ts";
import type { Elsewhere, Item, ItemWhole, Project, Release, Work } from "../src/shapes.ts";
import { LANTERN, withProjects } from "../standin/made.ts";
import { BROWSERS, KINDS, panel, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const AT = `projects/${LANTERN}`;
const idOf = (nth: number): string => nth.toString(16).padStart(16, "0");
const LISTS = [{ key: "todo", name: "Todo" }, { key: "doing", name: "Doing" }, { key: "done", name: "Done" }];

/** Releases with work that stands in those ways: one letter each, `t` for to do, `w` for in progress and `d` for done. */
function planned(all: string[]): { shown: Parameters<typeof comingOf>[0]; releases: Release[] } {
  const byId = new Map<string, Item>();
  const releases = all.map((work, nth) => ({
    id: idOf(nth + 1), name: `E${nth + 1}`, epic: true as const,
    planned: [...work].map((is, at): Work => {
      const item = { id: idOf(1000 * (nth + 1) + at), number: 1, title: "", list: { t: "todo", w: "doing", d: "done" }[is]!, stands: is === "d" ? "done" : "lists" } as Item;
      byId.set(item.id, item);
      return { id: item.id, number: 1, title: "", stands: item.stands };
    }),
  }));
  return { shown: { byId, lists: LISTS, finished_list: "done" } as unknown as Parameters<typeof comingOf>[0], releases };
}
const first = (all: string[]): [string[], string] => {
  const { shown, releases } = planned(all);
  const of = comingOf(shown, { releases });
  return [of.first.map(({ release }) => release.name), of.rest];
};

test("what comes out next is all of it up to six, and of more what only waits to come out, then what somebody works on", () => {
  assert.deepEqual(first(["t", "", "w", "d", "t", "t"]), [["E1", "E2", "E3", "E4", "E5", "E6"], ""]);
  assert.deepEqual(first(["t", "", "tw", "dd", "td", "w", "t", "t"]), [["E4", "E3", "E6"], "5 more, with no work in progress"]);
  // More is in progress than stands there, or nothing is: then the line says nothing of that.
  assert.deepEqual(first(["w", "w", "w", "w", "w", "w", "t"]), [["E1", "E2", "E3", "E4", "E5"], "Show all 7"]);
  assert.deepEqual(first(["t", "td", "t", "t", "t", "t", "t"]), [["E1", "E2", "E3", "E4", "E5"], "Show all 7"]);
  // What is out and what was dropped is not to come.
  const { shown, releases } = planned(["t", "t", "t"]);
  releases[0]!.published = "2026-12-20";
  releases[1]!.dropped = true;
  assert.deepEqual(comingOf(shown, { releases }).all.map(({ release }) => release.name), ["E3"]);
});

test("a roadmap item that is in a release is none of the work that is counted there", () => {
  const { shown, releases } = planned(["wdt", "t"]);
  const goal = releases[0]!.planned![2]!;
  releases[0]!.roadmap = [{ id: goal.id, number: 1, title: "" }];
  releases[1]!.roadmap = [{ id: releases[1]!.planned![0]!.id, number: 1, title: "" }];
  const [one, none] = comingOf(shown, { releases }).all;
  assert.deepEqual([one!.work, one!.counts.done, one!.counts.lists], [2, 1, 1]);
  assert.equal(none!.work, 0);
});

test("of several epics none is the next, and a version is", () => {
  const epic = (name: string) => ({ id: name, name, epic: true as const });
  assert.equal(nextOf([epic("A"), epic("B")]), 2);
  assert.deepEqual(nextOf([epic("A")]), [epic("A")]);
  assert.deepEqual(nextOf([{ id: "1", name: "1.7" }, { id: "2", name: "1.8" }]), [{ id: "1", name: "1.7" }]);
  assert.deepEqual(nextOf([]), []);
});

test("a key stands where a number would, and both find the work item", () => {
  assert.equal(numbered({ number: 41, key: "FERRY-41" }), "FERRY-41");
  assert.equal(numbered({ number: 41 }), "41");
  const item = { number: 41, key: "FERRY-41", title: "The boarding pass", tags: [] as string[] } as Item;
  for (const asked of ["41", "#41", "FERRY-41", "ferry-41", "boarding"]) assert.ok(hasWords(item, asked), asked);
  for (const asked of ["FERRY-4", "4", "FERRY-41 quay"]) assert.ok(!hasWords(item, asked), asked);
});

const card = (more: Partial<Elsewhere>): Elsewhere => ({ tool: "jira", id: "10041", key: "FERRY-41", board: "Ferry app", list: "In Progress", stands: "open", ...more }) as Elsewhere;

test("what another tool says too stands in lines, and how it ended there beside where it is", () => {
  const lines = [{ name: "Priority", text: "High" }, { name: "Linked", text: "blocks", key: "FERRY-42" }, { name: "Linked", text: "relates to", key: "HARBOUR-112" }, { name: "Resolution", text: "Won’t do" }];
  assert.deepEqual(rowsOf(card({ added: { lines } })).map(({ name, all }) => [name, all.length]), [["Priority", 1], ["Linked", 2]]);
  assert.deepEqual(rowsOf(card({ added: { due: "2027-01-05T12:00:00Z" } })), []);
  assert.equal(cardWords(card({ stands: "done", added: { lines } }), "Done", []), "as “Won’t do” there");
  assert.equal(cardWords(card({ stands: "done" }), "Done", []), "done there");
  assert.equal(cardWords(card({ stands: "done", files: 2 }), "Done", []), "done there, with 2 files");
  // What is dropped here is done nowhere.
  assert.equal(cardWords(card({ stands: "done" }), "Done", [], undefined, true), "finished there");
  assert.equal(cardWords(card({ stands: "done", files: 2, added: { lines } }), "Done", [], undefined, true), "as “Won’t do” there, with 2 files");
  // One that went without having been deleted says which way, and since when where the history knows it.
  const gone = (way: "for some" | "unreadable", what?: string) => cardWords(card({ stands: "deleted", gone: way }), "Done", what ? [{ at: "2027-01-05T12:00:00Z", by: "", what }] : []);
  assert.equal(gone("for some", "closed; is shown only to some people in Jira"), `shown only to some people there since ${dayOf("2027-01-05T12:00:00Z", "short")}, no longer followed`);
  assert.equal(gone("for some"), "shown only to some people there, no longer followed");
  assert.equal(gone("unreadable", "cannot be read in Jira any more"), `not readable there since ${dayOf("2027-01-05T12:00:00Z", "short")}`);
  assert.equal(gone("unreadable"), "cannot be read there any more");
  assert.deepEqual([{ stands: "deleted" }, { stands: "deleted", gone: "unreadable" }, { stands: "deleted", gone: "for some" }, { stands: "done" }].map((one) => hasWayThere(one as Elsewhere)), [false, false, true, true]);
  assert.deepEqual(["trello", "jira"].map(startInTool), ["On Trello", "In Jira"]);
  const theirs = { tool: "jira", by: "kim" };
  assert.equal(toolSaid({ what: "closed; is shown only to some people in Jira", theirs }), "In Jira: shown only to some people; closed here");
  assert.equal(toolSaid({ what: "ended: done; cannot be read in Jira any more", theirs }), "In Jira: cannot be read any more; done here");
  assert.equal(toolSaid({ what: "reopened; comes from Jira again", theirs }), "In Jira: followed again; reopened here");
  assert.equal(toolSaid({ what: "comes from Jira again", theirs }), "In Jira: followed again");
  assert.deepEqual([toolSaid({ what: "deleted in Jira", theirs }), toolSaid({ what: "comes from Jira again" })], [undefined, undefined]);
  assert.equal(releaseThere({ tool: "jira", id: "1", is: "epic", key: "FERRY-15" }, "The winter…", "Ferry app"), "The epic FERRY-15 of Ferry app");
  assert.equal(releaseThere({ tool: "jira", id: "1", is: "version" }, "1.7", "Ferry app"), "The version 1.7 of Ferry app");
  // Our own first line stands under the name already, and goes only where it is ours to the letter.
  const [cut, whole, link] = [{ tool: "jira", id: "1", name: "The winter timetable, whole", link: "https://quay.example/v/1" }, { tool: "jira", id: "1" }, "https://quay.example/v/1"];
  const first = `Written in Jira: The winter timetable, whole, ${link}`;
  assert.deepEqual([`${first}\n\nIt is colder.`, first, `${first} again\n\nIt is colder.`, `It is colder.\n\n${first}`].map((text) => textOf(cut, "The winter…", text)), ["It is colder.", "", `${first} again\n\nIt is colder.`, `It is colder.\n\n${first}`]);
  assert.equal(textOf(whole, "1.7", "Written in Jira: 1.7\n\nIt is colder."), "It is colder.");
  assert.equal(textOf(whole, "1.7", "Written in Jira: 1.7\nPlanned in Jira for some day.\n\nIt is colder."), "Planned in Jira for some day.\n\nIt is colder.");
});

/** Lantern with these releases, and work of the stand-in in the first of them. */
function withComing(session: Session, releases: Release[]): { one: Project; work: ItemWhole[] } {
  withProjects(session.board());
  const { project: one } = (session.board().projects as unknown as { all: Map<string, { project: Project }> }).all.get(LANTERN)!;
  one.releases = releases;
  const work = [...session.board().held.values()].map(({ whole }) => whole).filter(({ kind, state }) => !kind && state === "open").slice(0, 2);
  return { one, work };
}
const asWork = ({ id, number, key, title, stands }: ItemWhole): Work => ({ id, number, ...(key && { key }), title, stands });

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      try {
        await run(session, session.page);
      } finally {
        await session.end().finally(() => opened.close());
      }
    });
  const coming = (page: Page) => page.getByRole("region", { name: "Comes out next" });

  each("a project says what comes out next, each opens, and the others come when somebody asks for them", async (session, page) => {
    const epics = Array.from({ length: 9 }, (_, nth): Release => ({ id: idOf(0xf0 + nth), name: `Epic ${nth + 1}`, epic: true }));
    const { one, work } = withComing(session, epics);
    for (const whole of work) whole.list = "doing";
    one.releases[6] = { ...epics[6]!, planned: work.map(asWork) };
    await session.open(AT);
    await coming(page).waitFor();
    assert.equal(await coming(page).getByRole("heading").innerText(), "Comes out next 9");
    assert.deepEqual(await coming(page).locator("li .title").allInnerTexts(), ["Epic 7"]);
    await coming(page).getByText("0 done, 2 on the lists").waitFor();
    await coming(page).getByRole("button", { name: "8 more, with no work in progress" }).click();
    assert.deepEqual(await coming(page).locator("li .title").allInnerTexts(), ["Epic 7", ...[1, 2, 3, 4, 5, 6, 8, 9].map((nth) => `Epic ${nth}`)]);
    assert.ok(await coming(page).locator("a").nth(1).evaluate((link) => link === document.activeElement), "the focus on the first that came");
    assert.equal(await coming(page).getByText("No work is in it yet").count(), 8);
    // Beside both, the line at the top does not say it again. In one column it does, and leads here.
    const line = page.locator(".of-project").getByText("Next: 9 releases.");
    assert.ok(await line.isHidden());
    await page.setViewportSize({ width: 390, height: 844 });
    await line.getByRole("link").click();
    assert.ok(await coming(page).evaluate((part) => part === document.activeElement));
    await coming(page).getByRole("link", { name: "Epic 7" }).click();
    await panel(page).getByRole("heading", { name: "Epic 7", level: 1, exact: true }).waitFor();
  });

  each("a part of the roadmap that has nothing is left out where it is said what comes out next", async (session, page) => {
    const { one } = withComing(session, []);
    for (const { whole } of session.board().held.values()) if (whole.kind) delete whole.in_project, delete whole.project;
    await session.open(AT);
    await page.getByText("Nothing is planned.").waitFor();
    assert.equal(await coming(page).count(), 0);
    one.releases = [{ id: idOf(0xf1), name: "1.8" }];
    session.board().act("one", { do: "comment-project", id: LANTERN, text: "1.8 is to come." } as never, { person: session.board().people[1]!, session: "worker" });
    await coming(page).getByText("1.8").waitFor();
    await until(async () => (await page.getByText(/^Nothing is (planned|in progress)\.$/).count()) === 0, "no part that has nothing");
  });

  each("a work item of another tool has its key, its release and its lines, and its release says which epic it is", async (session, page) => {
    const EPIC = idOf(0xf1);
    const long = "The winter timetable is out, in all four languages and on every quay";
    const { one, work } = withComing(session, [{ id: EPIC, name: "The winter timetable is out in all…", epic: true, elsewhere: { tool: "jira", id: "10015", is: "epic", key: "FERRY-15", name: long, link: "https://ferry.example.com/browse/FERRY-15" } }]);
    const [first, second] = work as [ItemWhole, ItemWhole];
    for (const [nth, whole] of work.entries()) Object.assign(whole, { key: `FERRY-${41 + nth}`, project: LANTERN, in_project: LANTERN, releases: [EPIC], elsewhere: card({ id: `1004${nth}`, key: `FERRY-${41 + nth}`, number: 41 + nth, link: `https://ferry.example.com/browse/FERRY-${41 + nth}` }) });
    first.elsewhere!.added = { lines: [{ name: "Priority", text: "High" }, { name: "Linked", text: "blocks", key: "FERRY-42", link: "https://ferry.example.com/browse/FERRY-42" }, { name: "Linked", text: "relates to", key: "HARBOUR-112", link: "https://ferry.example.com/browse/HARBOUR-112" }] };
    const theirs = { tool: "jira" };
    second.history = [
      { at: "2027-01-05T09:00:00Z", by: "", what: "is shown only to some people in Jira", theirs }, { at: "2027-01-05T10:00:00Z", by: "Kim Ortiz, on Jira", what: "comes from Jira again", theirs },
      { at: "2027-01-05T11:00:00Z", by: "", what: "cannot be read in Jira any more", theirs },
    ];
    one.releases[0]!.planned = work.map(asWork);
    const notes = (text: string) => (session.board().projects as unknown as { notes(release: string, text: string): void }).notes(EPIC, text);
    const line = `Written in Jira: ${long}, https://ferry.example.com/browse/FERRY-15`;
    notes(`${line}\n\nBoats go less often from November on.`);
    await session.open(`board/${first.id}`);
    await panel(page).getByText("FERRY-41").first().waitFor();
    const fact = (name: string) => panel(page).locator(`[data-fact="${name}"]`);
    assert.match((await fact("Jira").innerText()).replace(/\s+/g, " "), /Ferry app/);
    const says = panel(page).getByRole("region", { name: "What Jira says too" });
    assert.deepEqual(await says.locator("dt").allInnerTexts(), ["Priority", "Linked"]);
    await says.getByText("You can change these in Jira.").waitFor();
    // One that is here opens here, and of another its key alone is said.
    assert.equal(await says.getByRole("link", { name: "HARBOUR-112" }).getAttribute("href"), "https://ferry.example.com/browse/HARBOUR-112");
    await says.getByRole("link", { name: `FERRY-42 ${second.title}` }).click();
    await panel(page).getByRole("heading", { name: second.title, exact: true }).waitFor();
    // What the tool alone does stands behind its name, also where somebody is known.
    await panel(page).getByRole("button", { name: "2 changes before this one" }).click();
    const told = await panel(page).locator("li.event").filter({ hasText: "Jira:" }).allInnerTexts();
    const want = ["In Jira: shown only to some people", "In Jira: followed again", "In Jira: cannot be read any more"];
    assert.ok(told.length === 3 && want.every((words, nth) => told[nth]!.startsWith(`${words} `)), told.join(" | "));
    // The line changes the release, as the others there do. What opens it is the project's page.
    assert.equal(await fact("Release").textContent(), "ReleaseRelease: The winter timetable is out in all…");
    assert.equal(await fact("Release").getByRole("link").count(), 0);
    await session.open(AT);
    await coming(page).getByRole("link").first().click();
    await panel(page).getByText("Not out yet. The epic FERRY-15 of Lantern, open it in Jira").waitFor();
    await panel(page).getByText(long, { exact: true }).waitFor();
    assert.deepEqual(await panel(page).locator(".lines .number").allInnerTexts(), ["FERRY-41", "FERRY-42"]);
    // What the server writes first for a reader that shows nothing else of where it is from is not said again here.
    const its = panel(page).getByRole("region", { name: "Its notes" });
    assert.equal((await its.innerText()).trim(), "Boats go less often from November on.");
    notes(line);
    await session.open(AT);
    await coming(page).getByRole("link").first().click();
    await panel(page).getByText(long, { exact: true }).waitFor();
    await its.waitFor({ state: "detached" });
  });

  withEachLetters(each, "each line of another tool has its name beside the first of what it says, on a phone as well, where the facts above it are chips", async (session, page) => {
    const { work: [whole] } = withComing(session, []);
    Object.assign(whole!, { key: "FERRY-41", elsewhere: card({ added: { lines: [{ name: "Priority", text: "High" }, { name: "Linked", text: "blocks", key: "FERRY-42" }, { name: "Linked", text: "relates to", key: "HARBOUR-112" }] } }) });
    await session.open(`board/${whole!.id}`);
    const rows = panel(page).getByRole("region", { name: "What Jira says too" }).locator("dl > div");
    for (const width of [1280, 760, 390]) {
      await page.setViewportSize({ width, height: 844 });
      await rows.first().waitFor();
      const all = await rows.evaluateAll((all) => all.map((row) => {
        const [name, text] = [row.querySelector("dt")!.getBoundingClientRect(), row.querySelector("dd")!.getBoundingClientRect()];
        return { width: name.width, height: name.height, isBefore: name.right <= text.left, below: Math.abs(name.top - text.top) };
      }));
      assert.ok(all.length === 2 && all.every(({ width, height, isBefore, below }) => width > 30 && height > 10 && isBefore && below < 8), `${width}: ${JSON.stringify(all)}`);
    }
  });
}
