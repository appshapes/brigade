// A release, which opens beside the page from where it is named.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import type { Item, Project, Release, Work } from "../src/shapes.ts";
import { HARBOUR, LANTERN, requirement, withProjects } from "../standin/made.ts";
import { BROWSERS, dialog, KINDS, panel, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone, ZONES } from "./when.ts";

const AT = `projects/${LANTERN}`;
const [FIRST, SECOND, THIRD, NEXT, GONE] = [1, 2, 3, 4, 5].map((nth) => `00000000000000f${nth}`) as [string, string, string, string, string];

/** A day of December 2026 as the page says it: in the west it is still that year, and a day of this year is said without it. */
const december = (day: number): string => `December ${day}${process.env.TZ === ZONES[1] ? "" : ", 2026"}`;

/** Gives Lantern releases: two that are out, one of a line of its own, one to come, and one that was dropped. */
function withReleases(session: Session): { one: Project; work: Work[] } {
  withProjects(session.board());
  const { project: one } = (session.board().projects as unknown as { all: Map<string, { project: Project }> }).all.get(LANTERN)!;
  const work = [...session.board().held.values()].map(({ whole }) => whole).filter(({ kind, state }) => !kind && state === "open").slice(0, 5).map(({ id, number, title, stands }) => ({ id, number, title, stands }));
  one.releases = [
    { id: FIRST, name: "1.3", published: "2026-12-10" },
    { id: SECOND, name: "1.4", published: "2026-12-20", carried: work.slice(0, 3), again: work.slice(2, 3), without: work.slice(3, 4) },
    { id: THIRD, line: "desktop", name: "0.9", published: "2026-12-21" },
    { id: NEXT, name: "1.5", planned: work.slice(4) },
    { id: GONE, name: "1.2", dropped: true, published: "2026-12-01" },
  ] as Release[];
  return { one, work };
}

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
  const line = (page: Page) => page.locator(".of-project").getByText("Released:");
  const says = (page: Page, name: string) => panel(page).getByRole("heading", { name, exact: true, level: 1 }).waitFor();

  inEachZone(each, "a release opens from the line of its project, and says what it carried and which came before", async (session, page) => {
    const { work } = withReleases(session);
    await session.open(AT);
    assert.match((await line(page).textContent())!, /^Released: 1\.4 and desktop 0\.9\. Next: 1\.5\./);
    await line(page).getByRole("link", { name: "1.4", exact: true }).click();
    await says(page, "Lantern 1.4");
    assert.equal(new URL(page.url()).pathname.split("/").slice(3).join("/"), `${AT}/release-${SECOND}`);
    assert.equal(await page.title(), "Lantern 1.4 · harbour");
    assert.ok(await panel(page).evaluate((one) => one === document.activeElement));
    await panel(page).getByText(`Came out on ${december(20)}`).waitFor();
    // What was opened again since it carried too, and what it came out without it did not.
    const carried = panel(page).getByRole("region", { name: "What it carried" });
    assert.equal(await carried.getByRole("heading").innerText(), "What it carried 3");
    assert.deepEqual(await carried.locator("a").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id)), work.slice(0, 3).map(({ id }) => id));
    assert.equal(await panel(page).getByText("The one before:").textContent(), `The one before: 1.3, ${december(10)}`);
    // On to the one before, about which nothing was written, and which has none before it.
    await panel(page).getByRole("link", { name: "1.3" }).click();
    await says(page, "Lantern 1.3");
    await panel(page).getByText("Nobody wrote down which work it carried.").waitFor();
    assert.equal(await panel(page).getByText("before:").count(), 0);
    // Whoever goes back in the browser is where they were.
    await page.goBack();
    await says(page, "Lantern 1.4");
    await carried.locator("a").first().click();
    await panel(page).getByRole("heading", { name: work[0]!.title, exact: true }).waitFor();
    await page.goBack();
    await says(page, "Lantern 1.4");
  });

  inEachZone(each, "one that is to come says what is to go out with it, and follows the board", async (session, page) => {
    const { one, work } = withReleases(session);
    await session.open(`${AT}/release-${NEXT}`);
    await says(page, "Lantern 1.5");
    await panel(page).getByText("Not out yet").waitFor();
    assert.equal(await panel(page).getByRole("region", { name: "What is to go out with it" }).locator("a").count(), 1);
    await panel(page).getByText("The one before: 1.4").waitFor();
    one.releases[3] = { id: NEXT, name: "1.5" };
    session.board().act("empty", { do: "comment-project", id: LANTERN, text: "Nothing is in it." } as never, { person: session.board().people[1]!, session: "worker" });
    await panel(page).getByText("No work is in it yet.").waitFor();
    one.releases[3] = { id: NEXT, name: "1.5", published: "2026-12-29T03:00:00Z", carried: work.slice(4) };
    session.board().act("out", { do: "comment-project", id: LANTERN, text: "It is out." } as never, { person: session.board().people[1]!, session: "worker" });
    // It says its hour, which is still the evening before in the west.
    await panel(page).getByText(`Came out on ${december(process.env.TZ === ZONES[1] ? 28 : 29)}`).waitFor();
    assert.equal(await panel(page).getByRole("region", { name: "What it carried" }).locator("a").count(), 1);
  });

  withEachLetters(each, "a release has its work by the roadmap item it is under, and what is under none last", async (session, page) => {
    const { one, work } = withReleases(session);
    const board = session.board();
    const [goal, empty, later] = board.order.map((id) => board.held.get(id)!.whole as unknown as Item) as [Item, Item, Item];
    // Nothing is under the second, and none of what is under the third goes out.
    for (const { whole } of board.held.values()) if (whole.roadmap === empty.id) delete whole.roadmap;
    board.held.get(work[4]!.id)!.whole.roadmap = later.id;
    for (const { id } of work.slice(0, 2)) board.held.get(id)!.whole.roadmap = goal.id;
    Object.assign(board.held.get(work[0]!.id)!.whole, { state: "done", stands: "done" });
    const of = ({ id, number, title }: Item, more: object) => ({ id, number, title, ...more });
    one.releases[3] = { id: NEXT, name: "1.5", planned: [...[goal, empty, later].map((one) => ({ ...of(one, {}), stands: one.stands })), ...work.slice(0, 3)], roadmap: [of(goal, { work: work.slice(0, 2).map(({ id }) => id), more: 1 }), of(empty, {}), of(later, { more: 1 })] } as Release;
    one.releases[1] = { ...one.releases[1]!, roadmap: [of(goal, { work: work.slice(0, 2).map(({ id }) => id), more: 2, unsaid: 3 }), of(later, { unsaid: 1 })] } as Release;
    await session.open(`${AT}/release-${NEXT}`);
    await says(page, "Lantern 1.5");
    const all = panel(page).getByRole("region", { name: "What is to go out with it" });
    // Work items are counted, and no roadmap items.
    assert.equal(await all.getByRole("heading").innerText(), "What is to go out with it 3");
    const its = all.getByRole("group", { name: goal.title });
    assert.match(await its.locator(".goal-of").innerText(), /\n1 done, 1 on the lists\. 1 more under it is not in this release$/);
    assert.deepEqual(await its.locator("li a").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id)), work.slice(0, 2).map(({ id }) => id));
    assert.deepEqual(await its.locator("progress").evaluate((one: HTMLProgressElement) => [one.value, one.max]), [1, 2]);
    const bare = all.getByRole("group", { name: empty.title });
    assert.match(await bare.innerText(), /\nNothing under it$/);
    assert.equal(await bare.locator("progress, li").count(), 0);
    assert.match(await all.getByRole("group", { name: later.title }).innerText(), /\nNone of its work is in this release$/);
    assert.deepEqual(await all.getByRole("group", { name: "Under no roadmap item" }).locator("a").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id)), [work[2]!.id]);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
    // Out, it has no bar; and the name of the roadmap item opens it.
    await session.open(`${AT}/release-${SECOND}`);
    const carried = panel(page).getByRole("region", { name: "What it carried" }).getByRole("group", { name: goal.title });
    assert.match(await carried.locator(".goal-of").innerText(), /\n2 done\. 2 more under it are not in this release\. Nobody has said of 3 more whether they were$/);
    assert.equal(await carried.locator("progress").count(), 0);
    // What is not known is said as that.
    assert.match(await panel(page).getByRole("group", { name: later.title }).innerText(), /\nNobody has said whether its finished work was in this release$/);
    await carried.locator(".goal-of").click();
    await panel(page).getByRole("heading", { name: goal.title, exact: true }).waitFor();
  });

  inEachZone(each, "a work item says which release it goes out in, by itself or with its roadmap item, and one press changes it", async (session, page) => {
    const { one, work } = withReleases(session);
    const board = session.board();
    one.releases.push({ id: "00000000000000f6", name: "1.6" }, { id: "00000000000000f7", name: "1.7" });
    const goal = board.held.get(board.order[0]!)!.whole;
    const item = board.held.get(work[1]!.id)!.whole;
    Object.assign(goal, { releases: [NEXT], in_project: LANTERN, project: LANTERN });
    Object.assign(item, { roadmap: goal.id, in_project: LANTERN, project: LANTERN });
    // An act is on the page before the board has it: what it named is read there, and nothing is set before it is.
    const names = (...ids: string[]) => until(() => Promise.resolve(JSON.stringify(item.releases ?? []) === JSON.stringify(ids)), `the board to have ${ids.join(" and ") || "none"}`);
    // The page keeps the rows it has, so what is set here is written by somebody, as on a board.
    let nth = 0;
    const told = () => board.act(`told-${(nth += 1)}`, { do: "comment", id: item.id, text: "Said." } as never, { person: board.people[1]!, session: "worker" });
    await session.open(`board/${item.id}`);
    const fact = panel(page).locator('[data-fact="Release"]');
    await fact.waitFor();
    assert.equal(await fact.textContent(), "ReleaseRelease: 1.5, as its roadmap item");
    // By its key alone, as every fact of it.
    await page.keyboard.press("Shift+O");
    const options = dialog(page).getByRole("option");
    assert.deepEqual(await options.evaluateAll((all) => all.map((one) => one.querySelector(".name")?.textContent ?? one.textContent)), ["1.5", "1.6", "1.7", "None of its own"]);
    await dialog(page).getByText("as its roadmap item").waitFor();
    await page.keyboard.press("2");
    await until(async () => (await fact.textContent()) === "ReleaseRelease: 1.6", "its own release");
    await names("00000000000000f6");
    // Undone, it goes out with its roadmap item again.
    await page.keyboard.press("ControlOrMeta+z");
    await until(async () => (await fact.textContent()) === "ReleaseRelease: 1.5, as its roadmap item", "what it was");
    await names();
    // In several, as a work item in Jira can be, each is ticked by itself, and one that is out is left as it is.
    item.releases = [SECOND, NEXT, "00000000000000f6"];
    item.in_releases = { [SECOND]: "carried" };
    told();
    const several = async (...names: string[]) => until(async () => (await fact.textContent()) === `ReleaseRelease: ${names.join(" and ")}`, names.join(" and "));
    await until(async () => /: .*1\.5.* 1\.6$/.test((await fact.textContent())!), "all of them");
    const before = board.position;
    const done = () => dialog(page).getByRole("button", { name: "Done" }).click();
    await fact.getByRole("button").click();
    await dialog(page).getByPlaceholder("Which releases does it go out in?").waitFor();
    assert.deepEqual(await options.evaluateAll((all) => all.map((one) => one.querySelector(".name")?.textContent ?? one.textContent)), ["1.5", "1.6", "1.7"]);
    await done();
    await dialog(page).waitFor({ state: "detached" });
    await fact.getByRole("button").click();
    await options.filter({ hasText: "1.7" }).click();
    await options.filter({ hasText: "1.5" }).click();
    await done();
    await names(SECOND, "00000000000000f6", "00000000000000f7");
    assert.equal(board.position, before + 1, "where nothing was ticked, nothing was written");
    await page.keyboard.press("ControlOrMeta+z");
    await until(() => Promise.resolve(!!item.releases?.includes(NEXT) && !item.releases.includes("00000000000000f7")), "what it was");
    // With no tick it goes out with its roadmap item again.
    item.releases = [NEXT, "00000000000000f6"];
    item.in_releases = {};
    told();
    await several("1.5", "1.6");
    await fact.getByRole("button").click();
    for (const name of ["1.5", "1.6"]) await options.filter({ hasText: name }).click();
    await done();
    await until(async () => (await fact.textContent()) === "ReleaseRelease: 1.5, as its roadmap item", "none of its own");
    await names();
    // Out with it, and one that nobody has said it was in.
    item.releases = [SECOND];
    for (const [how, words] of [["carried", `1.4, out since ${december(20)}`], ["unsaid", "1.4, not said whether it was in it"]] as const) {
      item.in_releases = { [SECOND]: how };
      told();
      await until(async () => (await fact.textContent()) === `ReleaseRelease: ${words}`, words);
    }
    // One that came out without it keeps it on the lists while it is named, so another one takes its place as well.
    item.releases = [SECOND];
    item.in_releases = { [SECOND]: "without" };
    told();
    await until(async () => (await fact.textContent()) === "ReleaseRelease: 1.4, which came out without it", "without it");
    await fact.getByRole("button").click();
    assert.equal(await options.locator(".said", { hasText: "now" }).count(), 0);
    await options.filter({ hasText: "None of its own" }).click();
    await until(async () => (await fact.textContent()) === "ReleaseRelease: 1.5, as its roadmap item", "it follows its roadmap item");
    await names();
    // Beside one that is to come, which is ticked, it goes with whatever is pressed.
    item.releases = [SECOND, "00000000000000f6"];
    told();
    await until(async () => (await fact.textContent()) === "ReleaseRelease: 1.6", "the one to come alone");
    await fact.getByRole("button").click();
    assert.equal(await options.filter({ has: page.locator(".said", { hasText: "now" }) }).locator(".name").textContent(), "1.6");
    await options.filter({ hasText: "1.6" }).click();
    await names("00000000000000f6");
    item.releases = [];
    told();
    await until(async () => (await fact.textContent()) === "ReleaseRelease: 1.5, as its roadmap item", "none of its own again");
    // The roadmap has what is still to come behind the project's name, and nothing that is out.
    goal.releases = [SECOND, NEXT];
    await session.open("roadmap");
    await page.locator(`[data-id="${goal.id}"]`).getByText("Lantern 1.5", { exact: true }).waitFor();
  });

  withEachLetters(each, "what a work item says of its release is one text, with no gap before its comma", async (session, page) => {
    const { work } = withReleases(session);
    const item = session.board().held.get(work[1]!.id)!.whole;
    Object.assign(item, { in_project: LANTERN, project: LANTERN, releases: [SECOND], in_releases: { [SECOND]: "carried" } });
    await session.open(`board/${item.id}`);
    const quiet = panel(page).locator('[data-fact="Release"] span.quiet');
    await quiet.waitFor();
    const gap = await quiet.evaluate((one) => {
      const name = document.createRange();
      name.selectNodeContents(one.previousSibling!);
      return one.getBoundingClientRect().left - name.getBoundingClientRect().right;
    });
    assert.ok(Math.abs(gap) < 1, `${gap}`);
  });

  inEachZone(each, "a release opens from a doubt with several causes and from what changed, and the focus comes back", async (session, page) => {
    withReleases(session);
    const kept = (session.board().projects as unknown as { all: Map<string, { requirements: { id: string; doubt?: unknown }[] }> }).all.get(LANTERN)!.requirements.find(({ id }) => id === requirement(5))!;
    const by = { at: "2026-12-20T10:00:00Z", by: "sam@example.com" };
    kept.doubt = { since: by.at, after: [{ cause: "demand", ...by }, { cause: "released", release: SECOND, ...by }, { cause: "released", release: THIRD, ...by }] };
    await session.open(`${AT}?since=2026-12-15`);
    const doubt = page.locator(`[id="${requirement(5)}"]`).getByRole("note");
    // Not `innerText`: WebKit leaves out the space at which a line ends before a link.
    assert.match((await doubt.textContent())!, new RegExp(`^In doubt since ${december(20)}, after what it asks for was changed, 1\\.4 came out and desktop 0\\.9 came out\\. That may have changed it\\. Is it still so\\?`));
    const link = doubt.getByRole("link", { name: "desktop 0.9" });
    // By the keyboard alone: there, and back to where they were.
    await link.focus();
    await page.keyboard.press("Enter");
    await says(page, "Lantern desktop 0.9");
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
    assert.ok(await link.evaluate((one) => one === document.activeElement));
    const told = page.getByRole("region", { name: "What changed" }).getByRole("link", { name: /^1\.4 came out/ });
    await told.focus();
    await page.keyboard.press("Enter");
    await says(page, "Lantern 1.4");
    // The day that the page goes back to is another one, and the release stays open.
    await page.getByRole("button", { name: `Since ${december(15)}` }).click();
    await dialog(page).getByRole("option", { name: "The last 30 days" }).click();
    await until(async () => !page.url().includes("2026-12-15"), "another day");
    await says(page, "Lantern 1.4");
    await panel(page).getByRole("button", { name: "Hide this panel" }).click();
    // They were at the day since, so the focus goes to the first place that names it.
    await until(() => line(page).getByRole("link", { name: "1.4", exact: true }).evaluate((one) => one === document.activeElement), "the focus on its name");
    await told.focus();
    await page.keyboard.press("Enter");
    await says(page, "Lantern 1.4");
    await page.keyboard.press("Escape");
    await until(() => told.evaluate((one) => one === document.activeElement), "the focus on its line");
  });

  each("the question whether it is so now that a release is out opens that release", async (session, page) => {
    withReleases(session);
    const all = (session.board().projects as unknown as { all: Map<string, { requirements: { id: string; coming?: unknown[] }[] }> }).all.get(LANTERN)!.requirements;
    const ahead = { version: "7b1c22d9", is: "holds", since: { releases: [SECOND] }, at: "2026-12-13T09:00:00Z", by: "dana@example.com" };
    for (const nth of [4, 8]) all.find(({ id }) => id === requirement(nth))!.coming = [ahead];
    await session.open(AT);
    // The project comes after the page, with an answer of its own, and what it asks is there with it.
    await line(page).waitFor();
    const asks = page.getByRole("note").filter({ hasText: "1.4 is out." });
    assert.equal(await asks.count(), 3);
    for (const one of await asks.all()) {
      const link = one.getByRole("link", { name: "1.4" });
      await link.click();
      await says(page, "Lantern 1.4");
      await page.keyboard.press("Escape");
      await until(() => link.evaluate((one) => one === document.activeElement), "the focus on the name in the question");
    }
  });

  withEachLetters(each, "in a narrow window a release has the page to itself, and one that carried nothing says so", async (session, page) => {
    const { one } = withReleases(session);
    await page.setViewportSize({ width: 390, height: 780 });
    await session.open(AT);
    await line(page).getByRole("link", { name: "1.4", exact: true }).click();
    await says(page, "Lantern 1.4");
    assert.equal(await line(page).isVisible(), false);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
    await panel(page).getByRole("button", { name: "Hide this panel" }).click();
    await line(page).waitFor();
    // It came out, and with none of what was to go out with it.
    one.releases[0]!.without = one.releases[1]!.carried!;
    await session.open(`${AT}/release-${FIRST}`);
    await panel(page).getByText("It carried none of the work that was to go out with it.").waitFor();
  });

  each("no key takes a release for a work item, and none goes on to one", async (session, page) => {
    withReleases(session);
    await session.open(AT);
    await line(page).getByRole("link", { name: "1.4", exact: true }).click();
    await says(page, "Lantern 1.4");
    for (const key of ["s", "a", "e", "l", "j", "k"]) await page.keyboard.press(key);
    assert.ok(await panel(page).evaluate((one) => one === document.activeElement), "the focus stays in it");
    assert.equal(await page.locator("dialog[open]").count(), 0);
    await says(page, "Lantern 1.4");
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("hide the release");
    await dialog(page).getByText("Hide the release beside the page").waitFor();
    await page.keyboard.press("Enter");
    await panel(page).waitFor({ state: "detached" });
  });

  each("the address of a release leads to it from anywhere, and says so when the board has none", async (session, page) => {
    withReleases(session);
    for (const its of [AT, `projects/${HARBOUR}`]) {
      for (const id of its === AT ? [GONE, "00000000000000ff"] : [FIRST]) {
        await session.open(`${its}/release-${id}`);
        await says(page, "The board has no such release");
        assert.ok(!(await page.title()).includes("1."), await page.title());
      }
    }
    await panel(page).getByRole("button", { name: "To the project" }).click();
    await panel(page).waitFor({ state: "detached" });
    // Beside another page than its project's, it is found all the same.
    await session.open(`home/release-${FIRST}`);
    await says(page, "Lantern 1.3");
    assert.equal(await page.title(), "Lantern 1.3 · harbour");
    await session.open("board/release-00000000000000ff");
    await says(page, "The board has no such release");
  });

  withEachLetters(each, "its notes stand above what it carried, and are asked for when it is opened", async (session, page) => {
    withReleases(session);
    const board = session.board();
    const asked = () => session.server.asked.get("release") ?? 0;
    const notes = panel(page).getByRole("region", { name: "Its notes" });
    board.notes(SECOND, "**Who must act:** nobody.\n\n# New\n\n- An invoice is a [file](https://example.com/file) too,\n  **as it\n  was**.\n\n## Small\n\n- <b>One</b>");
    board.notes(NEXT, "What is to come.");
    await session.open(AT);
    await line(page).getByRole("link", { name: "desktop 0.9", exact: true }).click();
    await says(page, "Lantern desktop 0.9");
    assert.equal(asked(), 0, "the project's page and a release without notes ask for none");
    assert.equal(await panel(page).getByText("notes").count(), 0);
    // A server that does not answer is asked again, and the rest of the release is there meanwhile.
    session.server.switches.failing.set("release", { code: "unavailable", message: "Not now.", retryable: true });
    await line(page).getByRole("link", { name: "1.4", exact: true }).click();
    await panel(page).getByText("Reading its notes…").waitFor();
    await panel(page).getByRole("region", { name: "What it carried" }).waitFor();
    session.server.switches.failing.delete("release");
    await notes.waitFor();
    // Under the name of the release its headings begin with the second level, and nothing of it is read as HTML.
    assert.deepEqual(await panel(page).getByRole("heading").evaluateAll((all) => all.map((one) => `${one.tagName} ${one.textContent!.trim()}`)), ["H1 Lantern 1.4", "H2 New", "H3 Small", "H2 What it carried 3"]);
    assert.equal(await notes.getByRole("link", { name: "file" }).getAttribute("href"), "https://example.com/file");
    await notes.getByText("<b>One</b>").waitFor();
    assert.equal(await notes.getByRole("listitem").first().innerText(), "An invoice is a file too, as it was.");
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
    // One that is to come can have some, and they are read again whenever somebody writes them.
    await session.open(`${AT}/release-${NEXT}`);
    await notes.getByText("What is to come.").waitFor();
    const before = asked();
    board.notes(NEXT, "What is to come, in other words.");
    await notes.getByText("What is to come, in other words.").waitFor();
    assert.equal(asked(), before + 1);
    board.notes(NEXT, "");
    await notes.waitFor({ state: "detached" });
  });

  each("notes that two wrote at the same time say so in a line, with nothing to press", async (session, page) => {
    withReleases(session);
    const board = session.board();
    board.notes(SECOND, "Those of Dana.");
    await session.open(`${AT}/release-${SECOND}`);
    const notes = panel(page).getByRole("region", { name: "Its notes" });
    await notes.waitFor();
    assert.equal(await notes.textContent(), "Those of Dana.");
    board.notes(SECOND, "Those of Sam.", { person: board.people[1]!, session: "worker" });
    await notes.getByText("dana wrote other notes at the same time. Both are kept until somebody says which ones stand.").waitFor();
    assert.equal(await notes.getByText("Those of Sam.").count(), 1);
    assert.equal(await notes.getByText("Those of Dana.").count(), 0);
    assert.equal(await notes.getByRole("button").count(), 0);
    // Whoever reads can be one of them, and one can have removed what the others wrote.
    board.notes(SECOND, "", { person: board.people[0]! });
    await notes.getByText("You and dana wrote other notes at the same time. All are kept until somebody says which ones stand.").waitFor();
    assert.equal(await notes.locator(".marks").count(), 0);
  });

  each("on the page of all projects the names of releases are words, since the row is one link", async (session, page) => {
    withReleases(session);
    await session.open("projects");
    await page.getByText("Released: 1.4 and desktop 0.9").waitFor();
    assert.equal(await page.locator("#main a[data-release], #main a a").count(), 0);
  });
}
