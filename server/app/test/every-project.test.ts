// The page Projects: how every project stands, and what of all of them waits for an answer.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { BrowserContextOptions, Locator, Page } from "playwright-core";
import type { Requirement } from "../src/shapes.ts";
import { ofRequirement } from "../src/core/named.ts";
import { BEACON, FERRY, LANTERN, ofFour, PIER, withFour } from "../standin/made.ts";
import { BROWSERS, dayWords, dialog, hold, KINDS, saysToo, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone } from "./when.ts";

const SAM = { person: { id: "fedcba9876543210", name: "sam@example.com" }, session: "" };
const row = (page: Page, project: string, nth: number): Locator => page.locator(`[data-requirement="${ofRequirement(project, ofFour(project, nth))}"]`);
const stands = (page: Page, name: string): Locator => page.getByRole("region", { name: "How each project stands" }).getByRole("link", { name: new RegExp(`^${name}`) });
const there = (session: Session, project: string, nth: number): Requirement => session.board().projects.page(project).requirements.find(({ id }) => id === ofFour(project, nth))!;
const count = (page: Page, waits: number) => until(async () => (await page.getByRole("region", { name: "To answer" }).locator("header").innerText()).replace(/\s+/g, " ").trim() === `To answer ${waits}`, `${waits} to answer`);
/** Sam says that a work item breaks a requirement of Lantern. */
const breaks = (session: Session, nth: number) => session.board().act(`breaks ${nth}`, { do: "breaks", id: session.some(({ kind }) => !kind).id, add: [ofFour(LANTERN, nth)], remove: [] }, SAM);
const focused = (page: Page) => page.evaluate(() => document.activeElement?.closest("[data-requirement]")?.getAttribute("data-requirement") ?? document.activeElement?.localName);

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, { context = {}, isMade = true }: { context?: BrowserContextOptions; isMade?: boolean } = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
      try {
        if (isMade) withFour(session.board());
        await run(session, session.page);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  each("a project of which a work item is in progress under no roadmap item does not say that nothing is", async (session, page) => {
    const none = [...session.board().held.values()].map(({ whole }) => whole);
    for (const whole of none) if (whole.in_project === PIER) delete whole.in_project, delete whole.project;
    const [one] = none.filter(({ kind, state, roadmap }) => !kind && state === "open" && !roadmap);
    Object.assign(one!, { project: PIER, in_project: PIER, list: "todo", stands: "lists" });
    await session.open("projects");
    await stands(page, "Pier").getByText("Nothing is in progress").waitFor();
    session.board().act("sam takes it", { do: "move", id: one!.id, list: "doing" }, SAM);
    await until(async () => !(await stands(page, "Pier").innerText()).includes("Nothing is in progress"), "no word of it");
  });

  each("the side bar leads to every project, each with how it stands, and each leads to its page", async (session, page) => {
    await session.open("board");
    const heading = page.getByRole("navigation", { name: "The board" }).getByRole("link", { name: "Projects", exact: true });
    await heading.click();
    await page.waitForURL(/\/projects$/);
    assert.equal(await heading.getAttribute("aria-current"), "page");
    assert.match(await page.title(), /Projects/);
    const beacon = (await stands(page, "Beacon").textContent())!;
    // Read and copied as well, the parts have a space on both sides of the dot.
    assert.match(await stands(page, "Beacon").innerText(), /No release yet\s* · \s*Next/);
    for (const words of ["2 hold", "8 in part", "4 not yet", "19 await a release", "4 not said", "No release yet · Next: 0.1.0 · Now: "]) assert.ok(beacon.includes(words), `${words} in ${beacon}`);
    assert.ok(!beacon.includes("to answer"));
    await stands(page, "Lantern").getByText("6 to answer").waitFor();
    await stands(page, "Lantern").getByText("Released: plugin 0.67.0 and server 0.13.0 · Next: server 0.14.0").waitFor();
    await stands(page, "Pier").getByText("23 to answer").waitFor();
    await count(page, 30);
    await stands(page, "Beacon").click();
    await page.waitForURL(new RegExp(`/projects/${BEACON}`));
    // What awaits a release is a count of its own there too, and shows those alone.
    await page.getByRole("button", { name: "19 await a release" }).click();
    await until(async () => (await page.locator("[data-requirement]").count()) === 19, "those that await one");
    // Its work is done, and somebody has said with which release it holds: nothing more is asked.
    assert.equal(await page.getByText("to answer").count(), 0);
    await page.getByRole("navigation", { name: "Where you are" }).getByRole("link", { name: "Projects", exact: true }).click();
    await page.waitForURL(/\/projects$/);
  });

  each("a team with no project sees nothing of it", async (session, page) => {
    await session.open("board");
    assert.equal(await page.getByRole("link", { name: "Projects", exact: true }).count(), 0);
    await session.open("projects");
    await page.getByRole("button", { name: "Add the first project" }).click();
    await dialog(page).waitFor();
  }, { isMade: false });

  inEachZone(each, "what waits stands under what caused it, the newest first", async (session, page) => {
    await session.open("projects");
    await count(page, 30);
    const heads = await page.locator(".cause h3").allInnerTexts();
    assert.match(heads[0]!, new RegExp(`^Lantern’s server 0\\.13\\.0 came out ${dayWords("2026-12-27T10:00:00Z")}$`));
    assert.match(heads[1]!, new RegExp(`^\\d+ “.*” was done ${dayWords("2026-12-27T09:00:00Z")}$`));
    assert.match(heads[2]!, new RegExp(`^What Ferry’s R8 asks for was changed ${dayWords("2026-12-24T09:00:00Z")}$`));
    assert.match(heads[3]!, /^\d+ “.*” was done/);
    assert.equal(heads.length, 4);
    await page.getByText("It carried work for these 5. Are they still so?").waitFor();
    await page.getByText("It served these 23. Are they still so?").waitFor();
    await page.getByText("Nobody has said whether this holds. Does it?").waitFor();
    // One answer for all is offered once all of them are in sight.
    assert.equal(await page.getByRole("button", { name: /^Yes, all/ }).count(), 1);
    await page.getByRole("button", { name: "Show 17 more" }).click();
    await until(async () => (await focused(page)) === ofRequirement(PIER, ofFour(PIER, 7)), "the first that came");
    await page.getByRole("button", { name: "Yes, all 23 are still so" }).waitFor();
  });

  each("one answer for a group, and one undo for it", async (session, page) => {
    await session.open("projects");
    await page.getByRole("button", { name: "Yes, all 5 are still so" }).click();
    await page.getByRole("status").getByText("5 of Lantern are still so").waitFor();
    await until(async () => (await focused(page)) === ofRequirement(LANTERN, ofFour(LANTERN, 21)), "the focus on the last of them");
    await row(page, LANTERN, 4).getByText("Still so, said by you now").waitFor();
    await until(() => [4, 9, 12, 17, 21].every((nth) => !there(session, LANTERN, nth).doubt), "the board has all five");
    await count(page, 25);
    await stands(page, "Lantern").getByText("1 to answer").waitFor();
    await page.keyboard.press("z");
    await until(() => [4, 9, 12, 17, 21].every((nth) => there(session, LANTERN, nth).doubt), "all five in doubt again");
    await page.getByRole("button", { name: "Yes, all 5 are still so" }).waitFor();
    await count(page, 30);
    // The page asks each again, and nothing beside it asks the same.
    await page.getByRole("status").getByText("5 put back").waitFor();
    assert.equal(await page.getByText("What you did may change").count(), 0);
  });

  each("what was said ahead is confirmed for all of a release, as on the project's own page", async (session, page) => {
    const all = (session.board().projects as unknown as { all: Map<string, { requirements: Requirement[] }> }).all.get(LANTERN)!.requirements;
    const since = { releases: ["00000000000000f2"] };
    for (const nth of [35, 36, 37]) all[nth - 1]!.coming = [{ version: "7b1c22d9", is: "holds", since, at: "2026-12-26T09:00:00Z", by: "dana@example.com" } as never];
    await session.open("projects");
    await count(page, 33);
    await page.getByText("These 3 were expected with it. Are they so?").waitFor();
    await row(page, LANTERN, 35).getByText("Said to hold with server 0.13.0").waitFor();
    await page.getByRole("button", { name: "Yes, all 3 are so" }).click();
    await page.getByRole("status").getByText("All 3 are confirmed for server 0.13.0").waitFor();
    await until(() => [35, 36, 37].every((nth) => there(session, LANTERN, nth).mark?.is === "holds"), "all three hold");
    await page.keyboard.press("z");
    await until(() => [35, 36, 37].every((nth) => !there(session, LANTERN, nth).mark), "one undo for the three");
    await page.getByRole("button", { name: "Yes, all 3 are so" }).waitFor();
  });

  each("one that is refused says which, and waits as before", async (session, page) => {
    await session.open("projects");
    await count(page, 30);
    session.server.switches.refuse = { code: "forbidden", message: "Not that one.", retryable: false };
    await page.getByRole("button", { name: "Yes, all 5 are still so" }).click();
    const refused = page.getByRole("alert").filter({ hasText: "Not that one." });
    assert.match(await refused.innerText(), /R4 was not answered/);
    await row(page, LANTERN, 4).getByRole("button", { name: /^Yes/ }).waitFor();
    await until(() => [9, 12, 17, 21].every((nth) => !there(session, LANTERN, nth).doubt), "the other four");
    assert.ok(there(session, LANTERN, 4).doubt);
  });

  each("each is answered by itself, with Yes or with how it is, and keeps its place", async (session, page) => {
    await session.open("projects");
    await count(page, 30);
    await row(page, LANTERN, 9).getByRole("button", { name: /^Yes/ }).focus();
    await page.keyboard.press("Enter");
    await row(page, LANTERN, 9).getByText("Still so, said by you now").waitFor();
    await until(async () => (await focused(page)) === ofRequirement(LANTERN, ofFour(LANTERN, 9)), "the focus stays in its row");
    await page.getByRole("button", { name: "Yes, the other 4 are still so" }).waitFor();
    // By key, because Safari gives a button that is clicked no focus that could be lost.
    await row(page, LANTERN, 12).getByRole("button", { name: /^No/ }).focus();
    await page.keyboard.press("Enter");
    await dialog(page).getByText("Does not hold").first().click();
    await dialog(page).getByRole("button", { name: /^(Say|Save)/ }).focus();
    await page.keyboard.press("Enter");
    await row(page, LANTERN, 12).getByText(/said by you now/).waitFor();
    await until(() => there(session, LANTERN, 12).mark?.is === "does_not_hold", "how it is");
    await until(async () => (await focused(page)) === ofRequirement(LANTERN, ofFour(LANTERN, 12)), "the focus stays in its row after the dialog too");
    await row(page, LANTERN, 17).getByRole("button", { name: /^No/ }).focus();
    await page.keyboard.press("Enter");
    await dialog(page).waitFor();
    await page.keyboard.press("Escape");
    await until(async () => (await focused(page)) === ofRequirement(LANTERN, ofFour(LANTERN, 17)), "and when nothing was said");
    // Nobody ever said anything of this one: yes is that it holds.
    await row(page, LANTERN, 38).getByRole("button", { name: /^Yes/ }).click();
    await until(() => there(session, LANTERN, 38).mark?.is === "holds", "it holds");
    await count(page, 27);
    assert.equal(await page.locator(".cause").count(), 4);
  });

  withEachLetters(each, "what others do is there by itself, and moves nothing", async (session, page) => {
    await session.open("projects");
    await count(page, 30);
    const top = async (at: Locator) => (await at.boundingBox())!.y;
    const before = await top(row(page, PIER, 1));
    session.board().act("sam 1", { do: "same-requirement", id: ofFour(LANTERN, 9) }, SAM);
    await row(page, LANTERN, 9).getByText(/Still so, said by sam/).waitFor();
    assert.equal(await top(row(page, PIER, 1)), before);
    // Whose word it is, by a name that they were given too.
    const sam = session.board().people.find(({ id }) => id === SAM.person.id)!;
    session.board().call(sam, "Sam Rivers", sam.id);
    await row(page, LANTERN, 9).getByText("Still so, said by Sam Rivers (sam@example.com) now").waitFor();
    // Another one that comes is told of, and is there at a press.
    const work = session.some(({ serves, stands }) => !serves && stands !== "done");
    session.board().act("sam 2", { do: "serves", id: work.id, add: [ofFour(FERRY, 26)], remove: [] }, SAM);
    session.board().act("sam 3", { do: "state", id: work.id, is: "done" }, SAM);
    const came = page.getByRole("button", { name: "Something new for you" });
    await came.waitFor();
    assert.equal(await row(page, FERRY, 26).count(), 0);
    await came.click();
    await row(page, FERRY, 26).getByRole("button", { name: /^Yes/ }).waitFor();
    // What was answered is off the page with that.
    assert.equal(await row(page, LANTERN, 9).count(), 0);
  });

  each("a doubt that the page has not named yet is told of, and an answer that settled it says so", async (session, page) => {
    await session.open("projects");
    await count(page, 30);
    // Somebody else says that work breaks it, while its question for the release stands there.
    breaks(session, 4);
    await page.getByRole("button", { name: "Something new for you" }).waitFor();
    assert.equal(await row(page, LANTERN, 4).getByText("Also:").count(), 0);
    await row(page, LANTERN, 4).getByRole("button", { name: /^Yes/ }).click();
    await page.getByText(/Your answer on R4 counts for this too, which the page had not shown yet/).waitFor();
  });

  each("what else has it in doubt is named beside it", async (session, page) => {
    breaks(session, 4);
    await session.open("projects");
    await count(page, 30);
    await page.locator(".cause h3").filter({ hasText: "was said to break it" }).waitFor();
    assert.match(await row(page, LANTERN, 4).innerText(), /Also: server 0\.13\.0 came out/);
    assert.equal(await page.getByText("Also:").count(), 1);
  });

  each("where nothing waits, what comes is there at once", async (session, page) => {
    // Sam has answered everything.
    for (const project of [LANTERN, FERRY, PIER]) {
      for (const { id, doubt } of [...session.board().projects.page(project).requirements]) if (doubt) session.board().act(`same ${id}`, { do: "same-requirement", id }, SAM);
    }
    session.board().act("holds", { do: "mark-requirement", id: ofFour(LANTERN, 38), is: "holds" }, SAM);
    await session.open("projects");
    const nothing = page.getByText("Nothing waits for an answer.");
    await nothing.waitFor();
    breaks(session, 2);
    await row(page, LANTERN, 2).waitFor();
    await count(page, 1);
    assert.equal(await nothing.count(), 0);
    // From then on there is something that could move.
    breaks(session, 3);
    await page.getByRole("button", { name: "Something new for you" }).waitFor();
    assert.equal(await row(page, LANTERN, 3).count(), 0);
  });

  each("a dialog on what somebody else has answered meanwhile gives the focus back to its row", async (session, page) => {
    await session.open("projects");
    await row(page, LANTERN, 4).getByRole("button", { name: /^No/ }).press("Enter");
    await dialog(page).waitFor();
    session.board().act("sam 4", { do: "same-requirement", id: ofFour(LANTERN, 4) }, SAM);
    await row(page, LANTERN, 4).getByText("Still so, said by sam").waitFor();
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    await until(async () => (await focused(page)) === ofRequirement(LANTERN, ofFour(LANTERN, 4)), "the focus is in its row");
  });

  each("what was said for a release is asked about once, also when its work is done after it came out", async (session, page) => {
    // The work that serves Beacon's R15 is done, and it was said to hold with 0.1.0.
    const beacon = session.board().projects.page(BEACON);
    beacon.releases[0]!.published = "2026-12-20T10:00:00Z";
    session.board().projects.put(beacon);
    // The release came out first, and then the work was done.
    [...session.board().held.values()].find(({ whole }) => whole.serves?.includes(ofFour(BEACON, 15)))!.whole.updated_at = "2026-12-27T12:00:00Z";
    await session.open("projects");
    const asked = row(page, BEACON, 15);
    await asked.getByText("Said to hold with 0.1.0").waitFor();
    await asked.getByRole("button", { name: /^Yes/ }).click();
    await asked.getByText("Holds, said by you now").waitFor();
    assert.equal(await page.getByRole("button", { name: "Something new for you" }).count(), 0);
    await stands(page, "Beacon").click();
    await page.locator(`[data-requirement="${ofFour(BEACON, 15)}"], [data-requirement="${ofRequirement(BEACON, ofFour(BEACON, 15))}"]`).first().waitFor();
    assert.equal(await page.getByText("Nobody has said whether this holds").count(), 0);
  });

  each("a question stays as long as nobody answers it, whatever else is asked since", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { requirements: Requirement[] }> }).all.get(LANTERN)!.requirements[29]!;
    one.coming = [{ version: "7b1c22d9", is: "holds", since: { releases: ["00000000000000f2"] }, at: "2026-12-26T09:00:00Z", by: "dana@example.com" } as never];
    await session.open("projects");
    await count(page, 31);
    await row(page, LANTERN, 30).getByRole("button", { name: /^Yes/ }).waitFor();
    breaks(session, 30);
    await page.getByRole("button", { name: "Something new for you" }).waitFor();
    await row(page, LANTERN, 30).getByRole("button", { name: /^Yes/ }).waitFor();
    assert.equal(await row(page, LANTERN, 30).getByText("Asked no more").count(), 0);
  });

  each("what was refused needs no putting back", async (session, page) => {
    await session.open("projects");
    await count(page, 30);
    const answer = hold(session);
    session.server.switches.refuse = { code: "forbidden", message: "Not that one.", retryable: false };
    await page.getByRole("button", { name: "Yes, all 5 are still so" }).click();
    await row(page, LANTERN, 4).getByText("Still so, said by you now").waitFor();
    await page.keyboard.press("z");
    await page.getByText("5 put back").waitFor();
    let acts = 0;
    page.on("requestfinished", (request) => void (acts += request.url().endsWith("/act") ? 1 : 0));
    answer();
    // Five answers, of which one is refused, and what puts the other four back.
    await until(() => acts === 9, "all of them answered");
    await count(page, 30);
    assert.deepEqual(await page.getByRole("alert").filter({ hasText: "could not be put back" }).allInnerTexts(), []);
  });

  each("the keys go through what waits, and open it", async (session, page) => {
    await session.open("projects");
    await count(page, 30);
    await stands(page, "Pier").focus();
    await page.keyboard.press("j");
    assert.equal(await focused(page), ofRequirement(LANTERN, ofFour(LANTERN, 4)));
    await page.keyboard.press("ArrowDown");
    assert.equal(await focused(page), ofRequirement(LANTERN, ofFour(LANTERN, 9)));
    await page.keyboard.press("s");
    await dialog(page).waitFor();
    await page.keyboard.press("Escape");
    await until(async () => (await focused(page)) === ofRequirement(LANTERN, ofFour(LANTERN, 9)), "back on its row");
    await page.keyboard.press("Enter");
    await page.waitForURL(new RegExp(`/projects/${LANTERN}`));
  });

  withEachLetters(each, "what is out, next and in progress is read whole beside the side bar too, on one line where there is room", async (session, page) => {
    await session.open("projects");
    await stands(page, "Pier").waitFor();
    for (const [width, isOne] of [[761, false], [820, false], [760, true], [1280, true]] as const) {
      await page.setViewportSize({ width, height: 900 });
      const all = await page.locator(".standing .released-now").evaluateAll((all) => all.map((one) => ({ over: one.scrollWidth - one.clientWidth, isOne: one.clientHeight < 30 })));
      assert.equal(all.length, 4);
      assert.deepEqual(all.filter((one) => one.over > 0 || one.isOne !== isOne), [], `at ${width}`);
    }
  });

  withEachLetters(each, "on a phone nothing is cut off or moves under a finger", async (session, page) => {
    const name = "Lantern-with-a-name-that-is-as-long-as-they-may";
    session.board().act("sam 3", { do: "rename-project", id: LANTERN, name }, SAM);
    await session.open("projects");
    await page.getByRole("button", { name: "Yes, all 5 are still so" }).waitFor();
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
    await stands(page, name).waitFor();
    // What came out, what is next and what is in progress are there to be read.
    const about = await page.locator(".standing .released-now, .standing .released-now > span").evaluateAll((all) => all.map((one) => [one.scrollWidth - one.clientWidth, getComputedStyle(one).whiteSpace]));
    assert.ok(about.length > 4 && about.every(([over, wraps]) => Number(over) <= 0 && wraps === "normal"), JSON.stringify(about));
    await row(page, LANTERN, 4).scrollIntoViewIfNeeded();
    const height = (await row(page, LANTERN, 4).boundingBox())!.height;
    await row(page, LANTERN, 4).getByRole("button", { name: /^Yes/ }).click();
    await row(page, LANTERN, 4).getByText("Still so, said by you now").waitFor();
    assert.equal((await row(page, LANTERN, 4).boundingBox())!.height, height);
    await row(page, LANTERN, 9).getByRole("button", { name: /^No/ }).click();
    const over = await dialog(page).evaluate((box) => [box, ...box.querySelectorAll("*")].filter((one) => one.getBoundingClientRect().right > box.getBoundingClientRect().right + 0.5 || (one instanceof HTMLElement && one.matches("dialog, .inside, form") && one.scrollWidth > one.clientWidth)).map((one) => one.className));
    assert.deepEqual(over, [], "nothing of the dialog is cut off");
  }, { context: { viewport: { width: 320, height: 700 } } });
}
