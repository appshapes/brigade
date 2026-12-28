// Whose word something is, where the team's owner has not said who that is (work item 692): the label they typed can read as a
// colleague's, so it is said of them, on every page that says who wrote, decided, asked or said something.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { BrowserContextOptions, Page } from "playwright-core";
import { isUnsure, signed } from "../src/core/called.ts";
import { sessionOf } from "../src/core/sayings.ts";
import { projectAfter } from "../src/core/project.ts";
import type { Person, Project, Requirement } from "../src/shapes.ts";
import { LANTERN, requirement, withProjects } from "../standin/made.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, KINDS, panel, saysToo, Session } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const PHONE: BrowserContextOptions = { viewport: { width: 390, height: 844 }, hasTouch: true };
const MARK = "(name not confirmed)";
const TITLE = "The team’s owner has not said who this is";

test("whoever is none of the board's people is said to be that, and nobody is on a board that has none", () => {
  const people = [{ id: "1", name: "Dana Field", former_ids: ["9"] }, { id: "2", name: "sam@example.com" }];
  assert.deepEqual([undefined, "1", "9", "2", "7"].map((id) => isUnsure({ people }, "dana", id)), [true, false, false, false, true]);
  assert.equal(isUnsure({ people }, undefined, undefined), false, "nobody is named");
  assert.equal(isUnsure({ people: [] }, "dana", undefined), false);
  assert.deepEqual([signed({ people }, "dana", undefined), signed({ people }, "dana", "1", "Dana"), signed({ people: [] }, "dana", undefined)], [`dana ${MARK}`, "Dana", "dana"]);
  assert.equal(sessionOf({ people, you: "1" }, { by: "sam@example.com", text: "", on: [] } as never), `A session of sam ${MARK}`);
  assert.equal(sessionOf({ people: [], you: "" }, { by: "sam@example.com", text: "", on: [] } as never), "sam’s session");
});

test("what one says of a requirement is one's own before the server has answered", () => {
  const one = { id: "00000000000000e1", project: LANTERN, label: "R1", place: "5", title: { text: "It is there" }, text: { text: "" }, reads: "unsaid", comments: 0 };
  const project = { id: LANTERN, name: "Lantern", requirements: [one], releases: [], comments: [], history: [] } as unknown as Project;
  const { requirements } = projectAfter(project, { do: "mark-requirement", id: `requirement:${LANTERN}:${one.id}`, is: "holds" } as never, { at: "2026-12-20T10:00:00Z", by: "Kim Ortiz", by_id: "1" } as never);
  assert.equal(requirements[0]!.mark!.by_id, "1");
});

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, context: BrowserContextOptions = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
      try {
        await run(session, session.page);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  /** A story in which Dana wrote, and somebody who has her label and whom the owner has not said who they are. */
  const story = (session: Session) => {
    const board = session.board();
    const [you, dana] = board.people;
    const item = board.held.get(session.some(({ stands, kind }) => stands === "lists" && !kind).id)!.whole;
    const decided = { version: "a3", kind: "decision", question: "Which licence?", answer: "MIT", given_by: dana!.name, reads: "stands", how: "apart" };
    item.comments = [
      { at: "2026-11-02T08:00:00Z", by: dana!.name, by_id: dana!.id, text: "From Dana herself", version: "a1" },
      { at: "2026-11-03T08:00:00Z", by: dana!.name, session: "docs", text: "From somebody with her label", version: "a2" },
      // Dana's word, written down by whoever goes by her label.
      { at: "2026-11-04T08:00:00Z", by: dana!.name, text: "", version: "a3", decision: { ...decided, given_by_id: dana!.id } as never },
      { at: "2026-11-05T08:00:00Z", by: you!.name, by_id: you!.id, text: "", version: "a4", decision: { ...decided, version: "a4", question: "Which name?", answer: "Lantern" } as never },
    ];
    return { item, dana: dana! };
  };

  each("the story of a work item says it of whoever wrote, and of whose word a decision is", async (session, page) => {
    const { item, dana } = story(session);
    await session.open(`board/${item.id}`);
    const said = (text: string) => panel(page).locator(".story .comment", { hasText: text });
    const hers = said("From Dana herself");
    await hers.locator(".by").getByText("dana", { exact: true }).waitFor();
    assert.equal(await hers.locator(".not-confirmed, .unsure-of").count(), 0);
    const other = said("From somebody with her label");
    assert.match((await other.locator(".by").innerText()).replace(/\s+/g, " "), /dana \(name not confirmed\) in (the coding session )?docs/);
    assert.equal(await other.locator(".not-confirmed").getAttribute("title"), TITLE);
    assert.equal(await other.locator(".face.unsure-of").innerText(), "DA");
    // Her label alone does not make them her: who wrote it down is said.
    assert.match((await said("Which licence?").innerText()).replace(/\s+/g, " "), /dana \(name not confirmed\) decided.*Decided by dana(?! \()/);
    assert.match((await said("Which name?").innerText()).replace(/\s+/g, " "), /Kim Ortiz decided.*Decided by dana \(name not confirmed\)/);
    // The owner's word ends it, wherever it stands.
    for (const one of item.comments) {
      if (one.by === dana.name) one.by_id = dana.id;
      if (one.decision?.given_by === dana.name) one.decision.given_by_id = dana.id;
    }
    session.board().rename(dana, dana.name);
    await page.reload();
    await said("From somebody with her label").waitFor();
    assert.equal(await page.locator(".not-confirmed, .unsure-of").count(), 0);
  });

  withEachLetters(each, "Home says it whole where the line is cut, and leads the owner to where it ends", async (session, page) => {
    const board = session.board(TEAMS.large);
    const item = [...board.held.values()].map(({ whole }) => whole).filter(({ stands }) => stands === "lists").sort((a, b) => (a.updated_at < b.updated_at ? 1 : -1))[0]!;
    item.history.push({ at: item.updated_at, by: "somebody.with.a.label.that.is.longer.than.the.line.has.room@example.com", what: "moved to Doing, and then assigned to somebody whose name is as long as that" });
    await session.open("home", TEAMS.large);
    const row = page.locator(`#main .changes [data-id="${item.id}"], #main [data-id="${item.id}"]`).filter({ has: page.locator(".not-confirmed") }).first();
    await row.waitFor();
    const mark = row.locator(".not-confirmed");
    const [line, box] = await Promise.all([row.locator(".cut").boundingBox(), mark.boundingBox()]);
    assert.ok(box!.x + box!.width <= line!.x + line!.width + 0.5, "the mark is whole");
    assert.ok(box!.height < 24, "and on one line");
    assert.ok(box!.y < line!.y + 24, "the first of them");
    assert.ok(line!.height > 24 && line!.height < 48, "a phone has two lines for it");
    // The owner alone is told what ends it, and is led there.
    const asked = page.locator("#main .asked a");
    await asked.getByText("Until you answer, names on the board can read “name not confirmed”.").waitFor();
    assert.ok(await asked.locator(".small").evaluate((one) => one.scrollWidth <= one.clientWidth || getComputedStyle(one).display === "inline"), "none of it is cut");
    await asked.click();
    await page.getByRole("heading", { name: "These wait for your word" }).waitFor();
    await page.getByText("Until then, names on the board can read “name not confirmed”.").waitFor();
    assert.equal(await page.getByText("the owner has not said yet who that is").count(), 0);
  }, PHONE);

  each("People explains it to whoever has seen it and does not own the team, and to nobody else", async (session, page) => {
    const { item } = story(session);
    const words = page.getByText("Where the board says “name not confirmed”, the owner has not said yet who that is.");
    const toPeople = async () => {
      await page.getByRole("link", { name: "People" }).first().click();
      await page.getByRole("heading", { name: "In the team" }).waitFor();
      await page.locator(".folks li").first().waitFor();
    };
    await session.open("roadmap");
    await toPeople();
    assert.equal(await words.count(), 0, "nothing said it yet");
    await session.open(`board/${item.id}`);
    await panel(page).locator(".story .not-confirmed").first().waitFor();
    await toPeople();
    await words.waitFor();
    assert.equal(await page.getByText("These wait for your word").count(), 0);
  });

  each("the owner can say of whoever signed in while they waited that they are somebody new", async (session, page) => {
    const pat: Person = { id: "00000000000000f7", name: "pat@example.com", waits: true };
    session.board(TEAMS.large).people.push(pat);
    await session.open("people", TEAMS.large);
    const row = page.locator(".folks li").filter({ has: page.locator(".not-confirmed") });
    await row.waitFor();
    assert.equal(await row.count(), 1);
    assert.match(await row.innerText(), /pat.*\(name not confirmed\)/);
    const line = page.getByRole("listitem").filter({ hasText: "one person?" });
    await line.getByRole("button", { name: /^No, two people/ }).click();
    await line.waitFor({ state: "detached" });
    assert.equal(pat.waits, undefined);
  });

  each("whoever could be either of two is said to be somebody new, and to be neither", async (session, page) => {
    const one = (id: string): Person => ({ id, name: `pat-${id.slice(-1)}@example.com` });
    session.board(TEAMS.large).people.push({ ...one("00000000000000f7"), waits: true }, one("00000000000000f8"));
    await session.open("people", TEAMS.large);
    const lines = page.getByRole("listitem").filter({ hasText: "one person?" });
    await lines.nth(1).waitFor();
    assert.equal(await lines.getByRole("button", { name: /^No, two people/ }).count(), 0);
    await lines.nth(1).getByRole("button", { name: /^No, somebody new/ }).click();
    await lines.first().waitFor({ state: "detached" });
    assert.equal(await lines.count(), 0);
  });

  each("somebody invited under a colleague's name is asked about as whom an invitation brought, and can be somebody new", async (session, page) => {
    const pat: Person = { id: "00000000000000f7", name: "Pat", waits: true };
    session.board(TEAMS.large).people.push(pat);
    await session.open("people", TEAMS.large);
    const line = page.getByRole("listitem").filter({ hasText: "You invited Pat" });
    await line.getByText("who has signed in. Is that the same person as").waitFor();
    await line.getByRole("button", { name: /^No, two people/ }).click();
    await line.waitFor({ state: "detached" });
    assert.equal(pat.waits, undefined);
  });

  each("somebody invited under a name that a colleague had before is asked about with those words", async (session, page) => {
    const board = session.board(TEAMS.large);
    board.people.push({ id: "00000000000000f7", name: "Robin", waits: true });
    await page.route("**/people", async (route) => {
      if (route.request().method() !== "POST") return route.continue();
      const answer = await (await route.fetch()).json();
      answer.result.waiting.find(({ into }: { into?: string }) => into).human_label = "Robin";
      return route.fulfill({ json: answer });
    });
    await session.open("people", TEAMS.large);
    const line = page.getByRole("listitem").filter({ hasText: "You invited Robin" });
    assert.match(await line.locator("span").first().innerText(), /Is that the same person as pat in the list below, who had that name before\?$/);
    // Who has another name by now is asked about for the one they were invited by.
    Object.assign(board.people.at(-1)!, { name: "Xavier", named: { label: "Robin", by_id: "00000000000000f7", at: "2026-03-01T08:00:00Z" } });
    await page.reload();
    await page.getByText("who was called Robin before?").waitFor();
  });

  each("somebody whom the board shows by no name of theirs is asked about with the one that their computer gave", async (session, page) => {
    session.board(TEAMS.large).people.push({ id: "00000000000000f7", name: "35c577d3", waits: true });
    await page.route("**/people", async (route) => {
      if (route.request().method() !== "POST") return route.continue();
      const answer = await (await route.fetch()).json();
      answer.result.waiting.find(({ into }: { into?: string }) => into).human_label = "robin";
      const one = answer.result.people.find(({ name }: { name: string }) => name === "35c577d3");
      Object.assign(one, { labels: ["robin"], installations: [{ principal_ref: "35c577d3-6f0e-4d43-8f1c-0000000000f7", human_label: "robin", active: true, confirmed: true }], accounts: undefined });
      return route.fulfill({ json: answer });
    });
    await session.open("people", TEAMS.large);
    const line = page.getByRole("listitem").filter({ hasText: "The computer of 35c577d3" });
    assert.equal(await line.locator("span").first().innerText(), "The computer of 35c577d3 calls its user robin. Is that the same person as pat in the list below, who had that name before?");
    await line.getByRole("button", { name: /^No, two people/ }).waitFor();
  });

  each("whoever invites somebody under a name that a colleague has is told that the person waits", async (session, page) => {
    const { people } = session.board(TEAMS.large);
    await session.open("people", TEAMS.large);
    const makes = async (name: string) => {
      await page.getByLabel("Their name").fill(name);
      await page.getByRole("button", { name: "Make a link" }).click();
      await page.getByLabel(`The link for ${name}`).waitFor();
    };
    const said = page.getByText("Somebody in the team goes by this name, or used to.");
    await makes("Robin of nowhere");
    assert.equal(await said.count(), 0);
    await makes(people[1]!.name.split("@")[0]!.toUpperCase());
    await said.waitFor();
    assert.match(await said.innerText(), /is shown as “name not confirmed” until you say here who they are\./);
  });

  each("a requirement's page says it of whoever said that it holds", async (session, page) => {
    withProjects(session.board());
    const { requirements } = (session.board().projects as unknown as { all: Map<string, { requirements: Requirement[] }> }).all.get(LANTERN)!;
    delete requirements[0]!.mark!.by_id;
    await session.open(`projects/${LANTERN}#${requirement(1)}`);
    await page.getByText(`said by dana ${MARK}`).first().waitFor();
    assert.equal(await page.getByText(`said by dana ${MARK}`).count(), 1, "the others are Dana's own");
  });
}
