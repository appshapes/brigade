// A project's page, and what of projects stands on the other pages.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import type { DecisionLine, ItemWhole, Project, Requirement } from "../src/shapes.ts";
import { LANTERN, HARBOUR, requirement, withProjects } from "../standin/made.ts";
import { BROWSERS, dayWords, dialog, drag, hold, KINDS, looked, panel, pick, saysToo, Session, tabTo, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { TEAMS } from "../standin/server.ts";
import { hasEnded } from "../src/core/view.ts";
import { inEachZone } from "./when.ts";

const AT = `projects/${LANTERN}`;
const row = (page: Page, nth: number): Locator => page.locator(`[id="${requirement(nth)}"]`);

/**
 * Keeps what a page is told by key and pointer from now on, and in which frame a choice of its open box moved, was chosen or
 * was drawn anew. What this gives ends a press that failed with all of it: once, in WebKit, the first press in a box that had
 * just opened chose nothing, and what Playwright says does not tell a press that never came from one that was undone.
 */
async function recorded(page: Page, choice: string): Promise<(error: Error) => Promise<never>> {
  await page.evaluate((choice) => {
    const from = performance.now();
    const record: string[] = ((window as { record?: string[] }).record = []);
    const say = (what: string) => void record.push(`${Math.round(performance.now() - from)} ms: ${what}`);
    const nameOf = (target: EventTarget | null) =>
      target instanceof Element ? `${target.localName} "${(target.closest("label") ?? target).textContent?.trim().slice(0, 20)}"` : "the window";
    const radio = () => [...document.querySelectorAll<HTMLInputElement>("dialog[open] input[type=radio]")].find((one) => one.closest("label")?.textContent?.startsWith(choice));
    for (const kind of ["keydown", "pointerdown", "pointerup", "pointercancel", "click", "change", "focusin", "blur"])
      addEventListener(kind, (event) => say([kind, "on", nameOf(event.target), event instanceof MouseEvent ? `at ${event.clientX},${event.clientY}` : ""].join(" ").trim()), true);
    // The last to hear of a click: what the app made of it is known here.
    addEventListener("click", (event) => say(`the click is over, ${event.defaultPrevented ? "refused" : "not refused"}, ${radio()?.checked ? "chosen" : "not chosen"}`));
    let last = "";
    let drawn: Element | undefined;
    let times = 0;
    const look = () => {
      const now = radio();
      if (now && now !== drawn) times++;
      drawn = now;
      const at = now?.closest("label")!.getBoundingClientRect();
      const seen = now && at ? `"${choice}" at ${[at.left, at.top, at.right, at.bottom].map(Math.round).join(",")}, ${now.checked ? "chosen" : "not chosen"}, drawn ${times} times` : `no "${choice}"`;
      if (seen !== last) say((last = seen));
      requestAnimationFrame(look);
    };
    look();
  }, choice);
  return async (error) => {
    // What comes late is worth knowing as well. A page that is gone does not take the place of what failed.
    await page.waitForTimeout(500).catch(() => {});
    const said = await page.evaluate(() => (window as { record?: string[] }).record ?? ["the page is another one"]).catch((gone: Error) => [`the page does not answer: ${gone.message}`]);
    saysToo(error, ["What the page was told and showed, from before the key:", ...said].join("\n  "));
    throw error;
  };
}

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, with_ = true) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      try {
        if (with_) withProjects(session.board());
        await run(session, session.page);
      } catch (error) {
        // The page's own faults say more of why than a wait that ran out.
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });
  const there = (session: Session, nth = 1): Requirement => session.board().projects.page(LANTERN).requirements.find(({ id }) => id === requirement(nth))!;
  const project = (session: Session): Project => session.board().projects.page(LANTERN);
  const fold = (page: Page, name: "What it is for" | "What it is not to do"): Locator => page.getByRole("button", { name, exact: true });
  /** Opens the window that gives a project another name, as somebody without a keyboard does. */
  const renames = async (page: Page): Promise<Locator> => {
    await page.locator(".side").getByRole("button", { name: /Kim Ortiz/ }).click();
    await page.getByRole("button", { name: /^Commands/ }).click();
    await dialog(page).getByRole("option", { name: "Rename the project" }).click();
    return dialog(page).getByLabel("What is it called?");
  };

  each("a team with no project sees no trace of any of it", async (session, page) => {
    await session.open("home");
    for (const to of ["home", "board", "roadmap", "lists"]) {
      await session.open(to);
      assert.doesNotMatch(await page.locator("body").innerText(), /project|requirement/i, to);
    }
    const { id } = session.some(({ roadmap }) => !!roadmap);
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    assert.doesNotMatch(await panel(page).locator("dl").first().innerText(), /project|serves/i);
    await page.keyboard.press("?");
    assert.doesNotMatch(await dialog(page).innerText(), /project|requirement/i);
  }, false);

  each("a team with no project begins one from the command menu, and has it on its pages then", async (session, page) => {
    await session.open("home");
    await page.keyboard.press("ControlOrMeta+k");
    assert.deepEqual((await dialog(page).getByRole("option").allInnerTexts()).filter((name) => /project|requirement/i.test(name)).map((name) => name.trim()), ["Add a project"], "that command alone");
    await page.keyboard.type("Add a project");
    await dialog(page).getByRole("option", { name: "Add a project" }).click();
    await dialog(page).getByLabel("What is it called?").fill("Breakwater");
    await page.keyboard.press("Enter");
    await page.getByRole("navigation").getByRole("link", { name: "Breakwater" }).waitFor();
    // On a phone the side bar is folded away: what says that it was added goes to it.
    await page.locator(".told").getByRole("button", { name: "Open it" }).click();
    await page.getByRole("heading", { level: 1, name: "Breakwater" }).waitFor();
    await page.getByRole("button", { name: "Add the first requirement" }).click();
    await page.keyboard.type("The first");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.getByRole("link", { name: "R1", exact: true }).waitFor();
  }, false);

  each("what was opened from a line that is gone when it is closed gives the focus to the line that is nearest", async (session, page) => {
    await session.open(AT);
    // One that leaves the project has no other link on the page, which would come first.
    const held = () => [...session.board().held.values()].map(({ whole }) => whole);
    for (const title of ["Night harbour", "Winter berths", "Spring berths"]) {
      theirs(session, { do: "add", kind: "roadmap", title });
      theirs(session, { do: "in-project", id: held().find((one) => one.title === title)!.id, project: LANTERN });
    }
    const lines = page.locator("ul.goals").filter({ hasText: "Winter berths" }).locator("li > a[data-id]").filter({ hasText: /berths|Night/ });
    await lines.nth(2).waitFor();
    const ids = await lines.evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!));
    assert.equal(ids.length, 3);
    const drops = async (nth: number) => {
      const link = page.locator(`ul.goals li > a[data-id="${ids[nth]}"]`);
      await link.focus();
      await page.keyboard.press("Enter");
      await panel(page).waitFor();
      theirs(session, { do: "in-project", id: ids[nth]!, project: null });
      await page.locator(`.project a[data-id="${ids[nth]}"]`).waitFor({ state: "detached" });
      await page.keyboard.press("Escape");
      await panel(page).waitFor({ state: "detached" });
    };
    const has = () => page.evaluate(() => (document.activeElement as HTMLElement).dataset.id ?? document.activeElement!.tagName);
    await drops(0);
    await until(async () => (await has()) === ids[1], "the line after it");
    const before = await lines.evaluateAll((all, last) => (all.find((one) => (one as HTMLElement).dataset.id === last)!.closest("li")!.previousElementSibling!.querySelector("a") as HTMLElement).dataset.id, ids[2]);
    await drops(2);
    await until(async () => (await has()) === before, "the line before it, where none is after it");
  });

  each("a work item that is closed beside the page gives the focus back to where it was opened", async (session, page) => {
    await session.open(AT);
    const [first, second] = [2, 3].map((nth) => there(session, nth).served_by!.map(({ id }) => id));
    const both = first!.find((id) => second!.includes(id));
    const isOn = (nth: number, id: string) => until(() => page.evaluate(([row, id]) => {
      const at = document.activeElement as HTMLElement;
      return at.dataset.id === id && at.closest("[data-requirement]")?.id === row;
    }, [requirement(nth), id] as const), `the focus on ${id} under R${nth}`);
    // Each has the same work, and the focus goes back to the one that was pressed.
    const shared = both ?? first![0]!;
    for (const nth of both ? [3, 2] : [2]) {
      await row(page, nth).locator(`a[data-id="${shared}"]`).click();
      await panel(page).waitFor();
      await page.keyboard.press("Escape");
      await panel(page).waitFor({ state: "detached" });
      await isOn(nth, shared);
    }
    // By its button too, and after another one was opened from it.
    await page.keyboard.press("Enter");
    await panel(page).waitFor();
    const other = session.some(({ kind }) => !kind).id;
    await page.evaluate((path) => (history.pushState({}, "", path), dispatchEvent(new PopStateEvent("popstate"))), `/app/${TEAMS.ours}/${AT}/${other}`);
    await until(() => page.url().endsWith(other), "another one beside it");
    await panel(page).getByRole("button", { name: "Hide this panel" }).click();
    await panel(page).waitFor({ state: "detached" });
    await isOn(2, shared);
    // Opened by a key on another link, it goes back to that one, and not to what was pressed before.
    const last = row(page, 7).locator("a[data-id]").or(row(page, 5).locator("a[data-id]")).last();
    const [lastId, lastRow] = await last.evaluate((link) => [(link as HTMLElement).dataset.id!, link.closest("[data-requirement]")!.id]);
    await last.focus();
    await page.keyboard.press("e");
    await panel(page).waitFor();
    await until(() => page.evaluate(() => document.activeElement?.matches("textarea, input") ?? false), "its title is written");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
    await isOn(Number.parseInt(lastRow!.slice(-1), 36), lastId!);
  });

  withEachLetters(each, "one that waits is opened from the list that is drawn while a work item is open, and the focus finds the one that is drawn after it", async (session, page) => {
    await page.setViewportSize({ width: 1500, height: 900 });
    await session.open(AT);
    const mine = session.board().people[0]!;
    const [one, two] = [...session.board().held.values()].map(({ whole }) => whole).filter(({ in_project, kind, stands }) => in_project === LANTERN && !kind && stands === "lists");
    for (const { id } of [one!, two!]) theirs(session, { do: "waits", id, on: [{ member: mine.name, member_id: mine.id, for: "a word" }] });
    const waits = page.locator(".on-narrow, .on-wide").filter({ visible: true });
    const isSeen = (id: string) => until(() => page.evaluate((id) => {
      const at = document.activeElement as HTMLElement;
      return at.dataset.id === id && !!at.closest(".on-wide") && at.getClientRects().length > 0;
    }, id), `the focus on ${id} where it is seen`);
    await waits.locator(`a[data-id="${one!.id}"]`).click();
    await panel(page).waitFor();
    await waits.locator(`a[data-id="${two!.id}"]`).click();
    await until(() => page.url().endsWith(two!.id), "the other beside it");
    await panel(page).getByRole("button", { name: "Hide this panel" }).click();
    await panel(page).waitFor({ state: "detached" });
    await isSeen(two!.id);
  });

  each("a press on a link within the page leaves the frame where it is", async (session, page) => {
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "does_not_hold" });
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 800 });
      await session.open(AT);
      const frame = () => page.evaluate(() => {
        const page = document.querySelector<HTMLElement>(".page.project")!;
        const all: string[] = [];
        for (let one = page.parentElement; one; one = one.parentElement) if (one.scrollTop > 0) all.push(`${one.tagName} by ${one.scrollTop}`);
        return { scrolled: all, isDown: page.scrollTop > 0 };
      });
      await page.locator("header").getByRole("link", { name: /in the last 7 days/ }).click();
      await until(async () => (await frame()).isDown, "what changed in the window");
      assert.deepEqual((await frame()).scrolled, []);
      await page.getByRole("region", { name: "What changed", exact: true }).getByRole("link", { name: /R4 was said not to hold/ }).click();
      await until(() => page.evaluate(() => !!document.activeElement?.closest("[data-requirement]")), "the focus on the requirement");
      assert.deepEqual((await frame()).scrolled, []);
    }
  });

  withEachLetters(each, "what is written of a requirement fits the narrowest window, and beside a work item each part has its own name", async (session, page) => {
    await page.setViewportSize({ width: 320, height: 800 });
    await session.open(AT);
    /** What of the dialog goes past the end of its box. */
    const past = () => page.evaluate(() => {
      const box = document.querySelector("dialog[open]")!;
      const end = box.getBoundingClientRect().right;
      return [...box.querySelectorAll("*")].filter((one) => one.getBoundingClientRect().right > end + 0.5).map(({ tagName }) => tagName);
    });
    const held = project(session).requirements.find(({ reads }) => reads === "holds")!;
    await page.locator(`[id="${held.id}"]`).getByRole("button", { name: /^Edit/ }).click();
    await page.getByRole("dialog", { name: `Edit ${held.label}` }).waitFor();
    assert.deepEqual(await past(), []);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Add a requirement" }).first().click();
    await page.getByRole("dialog").waitFor();
    assert.deepEqual(await past(), []);
    await page.keyboard.press("Escape");
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.locator("#main .of-goal[data-id]").first().click();
    await panel(page).waitFor();
    for (const name of ["Comments and history", "Comments and history of the project"]) {
      assert.equal(await page.getByRole("region", { name: new RegExp(`^${name}( \\d+)?$`) }).count(), 1, name);
    }
  });

  withEachLetters(each, "the number of a work item stands in one line wherever it is shown, and its line in its row, however long the title is", async (session, page) => {
    await session.open(AT);
    const { held } = session.board();
    const broken = [...held.values()].find(({ whole }) => whole.serves?.length && whole.kind)!.whole;
    theirs(session, { do: "breaks", id: [...held.values()].find(({ whole }) => !whole.kind && whole.in_project === LANTERN)!.whole.id, add: [broken.serves![0]!], remove: [] });
    let nth = 1000;
    for (const { whole } of held.values()) {
      whole.number = nth++;
      whole.title = `${whole.title}, and whatever else somebody has to say about it in a title that is longer than any line of a page has room for`;
    }
    const asked: string[] = [];
    for (const width of [1440, 1100, 390]) {
      await page.setViewportSize({ width, height: 900 });
      for (const path of [AT, `${AT}/${broken.id}`, "home", "board", "roadmap", `roadmap/${broken.id}`]) {
        await session.open(path);
        await page.locator(".number:visible").first().waitFor();
        const split = await page.locator(".number:visible, .of-goal b:visible").evaluateAll((all) => all.flatMap((one) => {
          const range = document.createRange();
          range.selectNodeContents(one);
          const lines = new Set([...range.getClientRects()].map(({ top }) => Math.round(top)));
          return lines.size > 1 ? [`${one.closest("[class]:not(.number)")?.className}: ${one.textContent}`] : [];
        }));
        const out = await page.locator(".need a:visible, .need button:visible, .page.project aside a:visible").evaluateAll((all) => all.flatMap((one) => {
          const over = one.getBoundingClientRect().right - one.closest(".need, aside")!.getBoundingClientRect().right;
          return over > 1 ? [`${one.className || one.tagName} is ${Math.round(over)} px out of its row`] : [];
        }));
        asked.push(...[...split, ...out].map((one) => `${path} at ${width}: ${one}`));
      }
    }
    assert.deepEqual([...new Set(asked)].slice(0, 12), []);
  });

  withEachLetters(each, "a refusal about a long title is all in the window, with what closes it", async (session, page) => {
    const need = (session.board().projects as unknown as { all: Map<string, { requirements: Requirement[] }> }).all.get(LANTERN)!.requirements[2]!;
    need.title = { ...need.title, text: "A title with as many words as somebody can think of when nobody has told them to stop writing one more ".repeat(3).trim() };
    const item = session.some(({ kind, list }) => !kind && list === "todo");
    session.board().held.get(item.id)!.whole.title = "Donaudampfschifffahrtsgesellschaftskapitaen".repeat(5);
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 800 });
      for (const [at, on] of [[AT, row(page, 3)], ["board?as=list", page.locator(`#main [data-id="${item.id}"]`)]] as const) {
        await session.open(at);
        session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
        await on.focus();
        if (at === AT) {
          await page.keyboard.press("m");
          await page.keyboard.type("A word");
          await page.keyboard.press("ControlOrMeta+Enter");
        } else await page.keyboard.press("i");
        const close = page.getByRole("button", { name: "I have read this" });
        await close.waitFor();
        const [box, all] = [(await close.boundingBox())!, (await page.locator(".told .refused").boundingBox())!];
        assert.ok(all.x >= 0 && all.x + all.width <= width && box.x + box.width <= width, `at ${width}: ${JSON.stringify([box, all])}`);
        await close.click();
      }
    }
  });

  inEachZone(each, "a project's page says what it must do, what is true of it and what comes", async (session, page) => {
    await session.open(AT);
    await page.getByRole("heading", { level: 1, name: "Lantern" }).waitFor();
    assert.match(await row(page, 1).innerText(), new RegExp(`Holds[^]*R1[^]*Since ${dayWords("2026-12-13")}, said by dana`));
    assert.match(await row(page, 2).innerText(), /In part[\s\S]*Does\s+Titles\.\s+Does not\s+Texts and comments\./);
    assert.match(await row(page, 3).innerText(), /Not yet/);
    assert.match(await row(page, 4).innerText(), /Not said/);
    assert.match(await row(page, 5).innerText(), new RegExp(`In doubt since ${dayWords("2026-12-20T10:00:00Z")}, after what it asks for was changed`));
    assert.deepEqual(await page.locator(".needs h2").allInnerTexts(), ["Notes", "Sharing", "On a phone"]);
    const goals = project(session).requirements[1]!.served_by!;
    assert.ok((await row(page, 2).innerText()).includes(goals[0]!.title));
    const now = page.getByRole("complementary", { name: "Its work" });
    assert.ok((await now.innerText()).includes(goals[0]!.title));
    await page.getByRole("button", { name: "3 not yet" }).click();
    assert.equal(await page.locator("[data-requirement]").count(), 3);
    await page.getByRole("button", { name: "3 not yet" }).click();
    assert.equal(await page.locator("[data-requirement]").count(), 12);
  });

  each("what is typed in a project's dialogs is there again after a sign-in, and after they were closed", async (session, page) => {
    await session.open(AT);
    const says = async () => {
      await row(page, 4).focus();
      await page.keyboard.press("s");
    };
    const typed = async () => {
      assert.equal(await dialog(page).getByRole("radio", { name: "In part" }).isChecked(), true);
      assert.equal(await dialog(page).getByRole("textbox", { name: "What it does", exact: true }).inputValue(), "The one.");
    };
    await says();
    await pick(dialog(page).getByRole("radio", { name: "In part" }));
    await dialog(page).getByLabel("What it does", { exact: true }).fill("The one.");
    session.server.switches.account = { id: "b2", provider: "google", name: "Robin", address: "robin@example.com" };
    await session.open("board", undefined, await session.context.newPage());
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    assert.equal(await page.getByText("The one.").count(), 0);
    session.server.switches.account = undefined;
    // The page that was there comes back first, and is then opened anew.
    const read = page.waitForResponse(/\/board$/);
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await read;
    await row(page, 4).waitFor();
    await says();
    await typed();
    await page.keyboard.press("Escape");
    await says();
    await typed();
    await dialog(page).getByLabel("What it does not").fill("The other.");
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await until(() => there(session, 4).reads === "in_part", "the mark");
    // One in which nothing was typed is forgotten.
    await row(page, 3).focus();
    await page.keyboard.press("s");
    await pick(dialog(page).getByRole("radio", { name: "Dropped" }));
    await page.keyboard.press("Escape");
    await row(page, 3).focus();
    await page.keyboard.press("s");
    assert.equal(await dialog(page).getByRole("radio", { name: "Dropped" }).isChecked(), false);
    await page.keyboard.press("Escape");
    const adds = async () => {
      await page.keyboard.press("ControlOrMeta+k");
      await page.keyboard.type("Add a project");
      await dialog(page).getByRole("option", { name: "Add a project" }).click();
    };
    await adds();
    await page.keyboard.type("Beacon");
    await page.keyboard.press("Escape");
    await adds();
    assert.equal(await dialog(page).getByLabel("What is it called?").inputValue(), "Beacon");
    await page.keyboard.press("Enter");
    await page.getByRole("heading", { level: 1, name: "Beacon" }).or(page.locator(".side").getByText("Beacon")).first().waitFor();
  });

  each("a mark is said by key, and everybody sees it", async (session, page) => {
    await session.open(AT);
    const other = await session.another();
    await session.open(AT, undefined, other);
    await row(page, 4).focus();
    await page.keyboard.press("s");
    await pick(dialog(page).getByRole("radio", { name: /^In part/ }));
    await dialog(page).getByLabel("What it does", { exact: true }).fill("The summary.");
    assert.ok(await dialog(page).getByRole("button", { name: "Say so" }).isDisabled());
    await dialog(page).getByLabel("What it does not").fill("The figures.");
    // Any other day is one that was, and is a day.
    await pick(dialog(page).getByRole("radio", { name: "another day" }));
    const day = dialog(page).getByLabel(/^The day/);
    for (const [typed, isTaken] of [["2026-02-30", false], ["2999-01-01", false], ["2026-1-1", false], ["2026-12-01", true]] as const) {
      await day.fill(typed);
      assert.equal(await dialog(page).getByRole("button", { name: "Say so" }).isEnabled(), isTaken, typed);
    }
    await pick(dialog(page).getByRole("radio", { name: "before all this" }));
    await page.keyboard.press("ControlOrMeta+Enter");
    await until(async () => /In part[\s\S]*The summary\.[\s\S]*The figures\.[\s\S]*Since before this was kept/.test(await row(other, 4).innerText()), "the mark on the other's page");
    const { mark } = there(session, 4);
    assert.deepEqual([mark!.is, mark!.does, mark!.does_not, mark!.since], ["in_part", "The summary.", "The figures.", { before: true }]);
  });

  // `pick` waits until the box stands still, so it cannot tell. In WebKit such a press was once not taken, and nobody knows why (work item 616).
  withEachLetters(each, "a choice is taken the moment its box is there", async (session, page) => {
    await session.open(AT);
    for (const name of ["In part", "It holds", "In part", "It holds"]) {
      await row(page, 4).focus();
      const tells = await recorded(page, name);
      await page.keyboard.press("s");
      const one = dialog(page).getByRole("radio", { name: new RegExp(`^${name}`) });
      const { x, y, height } = (await one.locator("xpath=ancestor::label").boundingBox())!;
      await page.mouse.click(x + 40, y + height / 2);
      if (!(await one.isChecked())) await tells(new Error(`a press chose nothing: ${name}`));
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
    }
  });

  each("a doubt is answered with one press", async (session, page) => {
    await session.open(AT);
    await page.getByRole("button", { name: "1 to answer" }).click();
    assert.equal(await page.locator("[data-requirement]").count(), 1);
    await row(page, 5).getByRole("button", { name: "Yes, it is still so" }).click();
    await until(async () => (await page.locator("[data-requirement]").count()) === 12, "all of them again once none is to answer");
    await until(() => !there(session, 5).doubt, "the doubt is gone from the board");
    assert.equal(await page.getByText("In doubt since").count(), 0);
  });

  each("a text is written where it stands, and one that holds asks what is another", async (session, page) => {
    await session.open(AT);
    await row(page, 3).focus();
    await page.keyboard.press("e");
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("A customer's address is sent once");
    await page.keyboard.press("Enter");
    await page.keyboard.type("And never twice.");
    await page.keyboard.press("Escape");
    await until(() => there(session, 3).title.text === "A customer's address is sent once" && there(session, 3).text.text === "And never twice.", "both texts on the board");
    await row(page, 1).focus();
    await page.keyboard.press("e");
    await dialog(page).getByRole("textbox", { name: "Title" }).fill("The invoice is shown in every language");
    await dialog(page).getByRole("button", { name: /^Something else/ }).click();
    await page.getByRole("heading", { name: "The invoice is shown in every language" }).waitFor();
    assert.notEqual(there(session, 1).title.text, "The invoice is shown in every language");
    await row(page, 1).getByRole("link", { name: "Will be replaced by R13" }).waitFor();
    await row(page, 2).focus();
    await page.keyboard.press("e");
    await dialog(page).getByRole("textbox", { name: "Title" }).fill("The sign-up form is kept");
    await dialog(page).getByRole("button", { name: "The same, in other words" }).click();
    await until(() => there(session, 2).title.text === "The sign-up form is kept", "the wording on the board");
    assert.equal(there(session, 2).reads, "in_part");
  });

  each("the project's own texts keep themselves, and two texts are both shown", async (session, page) => {
    await session.open(AT);
    const name = await renames(page);
    assert.equal(await name.inputValue(), "Lantern");
    // It is chosen as a whole, so what is typed takes its place.
    await page.keyboard.type("Lantern 2");
    await page.keyboard.press("Enter");
    await until(() => project(session).name === "Lantern 2", "the name on the board");
    await page.getByRole("link", { name: "Lantern 2" }).first().waitFor();
    await page.getByRole("heading", { level: 1, name: "Lantern 2" }).waitFor();
    await page.keyboard.press("z");
    await until(() => project(session).name === "Lantern", "the name put back");
    await page.locator(".told").getByText(/undone|put back/i).first().waitFor();
    await renames(page);
    await page.keyboard.type("Lantern 2");
    await dialog(page).getByRole("button", { name: "Rename the project" }).click();
    await until(() => project(session).name === "Lantern 2", "the name on the board again");
    await fold(page, "What it is for").click();
    await page.getByRole("button", { name: "Edit: What the project is for" }).click();
    await page.getByRole("textbox", { name: "What the project is for" }).fill("Mine.");
    const was = project(session).text!.text;
    session.board().act("theirs", { do: "edit-project", id: LANTERN, text: { was, is: "Theirs." } }, { person: session.board().people[1]! });
    await page.getByText("Somebody has changed this while you write").waitFor();
    await page.keyboard.press("Escape");
    await dialog(page).getByRole("heading", { name: "Two texts for the project Lantern 2" }).waitFor();
    await dialog(page).locator("[data-theirs]").getByText("Theirs.", { exact: true }).waitFor();
    await dialog(page).getByRole("button", { name: "Use mine" }).click();
    await until(() => project(session).text!.text === "Mine.", "mine on the board");
  });

  each("a requirement is added, moved, put under a heading and commented by key", async (session, page) => {
    await session.open(AT);
    await row(page, 2).focus();
    await page.keyboard.press("Shift+R");
    await page.keyboard.type("A note has an author");
    const under = dialog(page).getByLabel("Under the heading");
    assert.equal(await under.inputValue(), "Notes");
    for (const name of ["Sharing", "Notes"]) {
      await dialog(page).getByRole("button", { name, exact: true }).click();
      assert.equal(await under.inputValue(), name);
    }
    await under.focus();
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.getByRole("heading", { name: "A note has an author" }).waitFor();
    await until(() => project(session).requirements.length === 13, "it on the board");
    const added = project(session).requirements.at(-1)!;
    assert.deepEqual([added.heading, added.label], ["Notes", "R13"]);
    const mine = page.locator(`[id="${added.id}"]`);
    await mine.focus();
    await page.keyboard.press("Alt+ArrowUp");
    const order = () => [...project(session).requirements].sort((a, b) => (a.place < b.place ? -1 : 1)).filter(({ heading }) => heading === "Notes").map(({ label }) => label);
    await until(() => order().join() === "R1,R2,R3,R13,R4", "one place up");
    assert.ok(await mine.evaluate((row) => row === document.activeElement), "the focus stays with it");
    await page.keyboard.press("t");
    await page.keyboard.type("Sharing");
    await page.keyboard.press("Enter");
    await until(() => project(session).requirements.find(({ id }) => id === added.id)!.heading === "Sharing", "the other heading");
    await mine.focus();
    await page.keyboard.press("m");
    await page.keyboard.type("Who else?");
    await page.keyboard.press("ControlOrMeta+Enter");
    await mine.locator(".comment").getByText("Who else?").waitFor();
  });

  each("what serves a requirement is chosen from it, and a new roadmap item is one of them", async (session, page) => {
    await session.open(AT);
    await row(page, 9).getByRole("button", { name: /^Plan it/ }).or(row(page, 9).getByRole("button", { name: /^More/ })).first().click();
    if (await dialog(page).getByRole("option", { name: /^Put a roadmap item to it/ }).count()) await dialog(page).getByRole("option", { name: /^Put a roadmap item to it/ }).click();
    await dialog(page).getByRole("option", { name: "Add a roadmap item for it" }).click();
    await dialog(page).getByRole("textbox", { name: "Title" }).fill("Phones are told");
    await page.keyboard.press("ControlOrMeta+Enter");
    await row(page, 9).getByRole("link", { name: /Phones are told/ }).waitFor();
    await until(() => !!there(session, 9).served_by, "it serves on the board");
    const { id } = there(session, 9).served_by![0]!;
    const made = session.there(id);
    assert.deepEqual([made.kind, made.in_project, made.serves], ["roadmap", LANTERN, [requirement(9)]]);
  });

  each("work that is done asks at once whether what it serves holds now", async (session, page) => {
    const board = session.board();
    const goal = [...board.held.values()].map(({ whole }) => whole).find(({ serves }) => serves?.includes(requirement(4)))!;
    await session.open(`roadmap/${goal.id}`);
    await panel(page).getByRole("button", { name: "Close it" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    const asks = page.locator(".to-say").filter({ hasText: "R4" });
    await asks.getByText("Does it hold now?").waitFor();
    await asks.getByRole("button", { name: "It holds" }).click();
    await until(() => there(session, 4).reads === "holds", "it holds on the board");
    assert.equal(await asks.count(), 0);
  });

  withEachLetters(each, "nothing that is told lies over the open work item", async (session, page) => {
    const goal = [...session.board().held.values()].map(({ whole }) => whole).find(({ serves }) => serves?.includes(requirement(4)))!;
    await session.open(`roadmap/${goal.id}`);
    const told = page.locator(".told :is([role=status], [role=alert]) > div");
    const holds = async (which: string) => {
      for (const isAway of [true, false]) {
        await page.setViewportSize({ width: 1440, height: 900 });
        await page.keyboard.press("b");
        await until(() => page.evaluate((away) => "sideAway" in document.documentElement.dataset === away, isAway), "the side bar, or none");
        for (const [width, height] of [[2000, 900], [1440, 900], [1280, 800], [1000, 800], [900, 700], [761, 780], [760, 780], [740, 390], [390, 844], [390, 664], [320, 640]] as const) {
          await page.setViewportSize({ width, height });
          const [its, sheet, all] = [(await panel(page).boundingBox())!, (await page.locator("main").boundingBox())!, await told.evaluateAll((some) => some.map((one) => one.getBoundingClientRect().toJSON() as DOMRect))];
          const at = `${which}, ${width} by ${height}${isAway ? ", with no side bar" : ""}: ${JSON.stringify([its, all])}`;
          assert.ok(all.length > 0 && its.height >= height * 0.35, at);
          for (const one of all) {
            assert.ok(one.x >= sheet.x && one.right <= width && one.width >= 200, at);
            assert.ok(one.right <= its.x || one.top >= its.y + its.height, at);
          }
        }
      }
    };
    await panel(page).getByRole("button", { name: "Close it" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await page.locator(".to-say").filter({ hasText: "R4" }).waitFor();
    await holds("what is asked");
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await panel(page).focus();
    await page.keyboard.press("i");
    await page.locator(".told .refused").waitFor();
    session.server.switches.refuse = undefined;
    await holds("what is asked and what was refused");
    // What stands under it all is pressed, and what is told is there still.
    await panel(page).getByRole("textbox", { name: "Comment" }).fill("The gate has the list");
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await panel(page).locator("li").getByText("The gate has the list").waitFor();
    assert.deepEqual([await page.locator(".to-say").count(), await page.locator(".told .refused").count()], [1, 1]);
  });

  withEachLetters(each, "what is told lies over nothing that is done to chosen cards, with a work item open beside them", async (session, page) => {
    const item = session.some(({ roadmap }) => !roadmap);
    await session.open(`board/${item.id}`);
    await panel(page).getByRole("textbox", { name: "Comment" }).waitFor();
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await panel(page).focus();
    await page.keyboard.press("i");
    const told = page.locator(".told .refused");
    await told.waitFor();
    session.server.switches.refuse = undefined;
    await page.locator(".board [data-id]").first().focus();
    await page.keyboard.press("Space");
    const several = page.locator(".several");
    for (const [width, height] of [[2560, 900], [2000, 900], [1920, 900], [1440, 900], [1280, 800], [1100, 800], [1000, 800]] as const) {
      await page.setViewportSize({ width, height });
      const [one, bar, its] = [(await told.boundingBox())!, (await several.boundingBox())!, (await panel(page).boundingBox())!];
      const at = `${width}: ${JSON.stringify([one, bar, its])}`;
      assert.ok(one.y + one.height <= bar.y || one.x >= bar.x + bar.width || one.x + one.width <= bar.x, at);
      assert.ok(one.x + one.width <= its.x, at);
    }
  });

  withEachLetters(each, "the line that somebody writes at the top of a long text stays where it was when something is told", async (session, page) => {
    await page.setViewportSize({ width: 390, height: 664 });
    const item = session.some(({ roadmap }) => !roadmap);
    await session.open(`board/${item.id}`);
    let lets = () => {};
    const isLet = new Promise<void>((done) => (lets = done));
    await page.route("**/act", async (route) => (await isLet, route.continue()));
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await panel(page).focus();
    await page.keyboard.press("i");
    await page.locator(".told [role=status] > div").waitFor();
    await page.locator(".told [role=status] > div").waitFor({ state: "detached" });
    const box = panel(page).getByRole("textbox", { name: "Comment" });
    await box.fill(Array.from({ length: 80 }, (_, at) => `Line ${at + 10}`).join("\n"));
    // The cursor in line 41 of 80, and that line the third that is in sight.
    const line = () => box.evaluate((one: HTMLTextAreaElement) => {
      const its = one.getBoundingClientRect();
      return its.top + (its.height * 40) / 80 - one.closest(".body")!.getBoundingClientRect().top;
    });
    await box.evaluate((one: HTMLTextAreaElement) => {
      one.setSelectionRange(40 * 8, 40 * 8);
      const [its, body] = [one.getBoundingClientRect(), one.closest(".body")!];
      body.scrollBy(0, its.top + (its.height * 40) / 80 - body.getBoundingClientRect().top - 50);
    });
    const [before, high] = [await line(), (await panel(page).boundingBox())!.height];
    assert.ok(before > 30 && before < 70, `${before}`);
    lets();
    await page.locator(".told .refused").waitFor();
    await until(async () => (await panel(page).boundingBox())!.height < high, "the work item ends above it");
    // A frame later whatever scrolls has scrolled.
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    assert.ok((await line()) >= 20, `${await line()}`);
  });

  withEachLetters(each, "what somebody writes on a phone stays in sight when something is told", async (session, page) => {
    await page.setViewportSize({ width: 390, height: 664 });
    const item = session.some(({ roadmap }) => !roadmap);
    await session.open(`board/${item.id}`);
    let lets = () => {};
    const isLet = new Promise<void>((done) => (lets = done));
    await page.route("**/act", async (route) => (await isLet, route.continue()));
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await panel(page).focus();
    await page.keyboard.press("i");
    // What was done is told at once, and goes by itself. That it was refused is told while they write.
    await page.locator(".told [role=status] > div").waitFor();
    await page.locator(".told [role=status] > div").waitFor({ state: "detached" });
    const box = panel(page).getByRole("textbox", { name: "Comment" });
    await box.fill("The gate has the list\nand the north gate\nis lit");
    const send = panel(page).getByRole("button", { name: "Comment", exact: true });
    await send.evaluate((one) => one.scrollIntoView({ block: "end" }));
    const before = (await panel(page).boundingBox())!;
    lets();
    await page.locator(".told .refused").waitFor();
    await until(async () => {
      const [its, one, button] = [(await panel(page).boundingBox())!, (await box.boundingBox())!, (await send.boundingBox())!];
      return its.height < before.height && one.y >= its.y && button.y + button.height <= its.y + its.height;
    }, "the field and its button in sight above what is told");
    assert.equal(await box.evaluate((one) => one === document.activeElement), true);
  });

  each("a work item says its project and what it serves", async (session, page) => {
    const item = session.some(({ roadmap, in_project }) => !roadmap && !in_project);
    await session.open(`board/${item.id}`);
    await panel(page).focus();
    await page.keyboard.press("o");
    await page.keyboard.type("Lantern");
    await page.keyboard.press("Enter");
    await panel(page).getByRole("button", { name: "Project: Lantern" }).waitFor();
    await until(() => session.there(item.id).project === LANTERN, "it is of the project");
    await page.keyboard.press("Shift+B");
    await dialog(page).getByRole("option", { name: /R1 Show/ }).click();
    await dialog(page).getByRole("button", { name: "Done" }).click();
    await panel(page).getByRole("button", { name: "Breaks: R1" }).waitFor();
    await until(() => there(session, 1).broken_by?.[0]?.id === item.id, "it breaks R1");
    await session.open(AT);
    await row(page, 1).getByText("In doubt since").waitFor();
    assert.match(await row(page, 1).innerText(), new RegExp(`${item.number} “.*” was said to break it`));
  });

  each("the roadmap shows one project's alone, and moves go by what is seen", async (session, page) => {
    const board = session.board();
    await session.open("roadmap");
    const goals = page.locator(".goal [data-id]");
    const all = await goals.count();
    await page.getByRole("group", { name: "Project" }).getByRole("button", { name: "Lantern" }).click();
    await until(async () => (await goals.count()) < all, "fewer of them");
    const ids = await goals.evaluateAll((links) => links.map((link) => (link as HTMLElement).dataset.id!));
    assert.ok(ids.every((id) => board.held.get(id)!.whole.in_project === LANTERN));
    // The labels are on the project's page, which is read once somebody asks for them.
    await page.locator(".goal").first().getByText(/for R\d/).waitFor();
    const next = page.locator('[data-part="next"] .goal');
    const [first, second] = [0, 1].map((nth) => next.nth(nth).locator("[data-id]"));
    const id = (await second!.getAttribute("data-id"))!;
    await second!.focus();
    await page.keyboard.press("Alt+ArrowUp");
    await until(async () => (await first!.getAttribute("data-id")) === id, "it is the first of those that are seen");
    // It is told of among those too.
    const seen = await next.count();
    await page.getByText(`is 1 of ${seen} under Next on the roadmap of Lantern`).waitFor();
    await drag(page, next.first().locator(".title"), next.nth(1), "below");
    await page.getByText(`is 2 of ${seen} under Next on the roadmap of Lantern`).waitFor();
    await until(async () => (await second!.getAttribute("data-id")) === id, "it is dragged back");
    await page.reload();
    await goals.first().waitFor();
    assert.equal(await goals.count(), ids.length);
  });

  each("what was refused says why, and what was written is there again", async (session, page) => {
    await session.open(AT);
    await page.getByRole("button", { name: "Add a requirement" }).click();
    await page.keyboard.type("SECRET-SHAPED words");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.getByRole("alert").getByText("This looks like it has a password").waitFor();
    assert.equal(project(session).requirements.length, 12);
    assert.equal(await page.getByRole("button", { name: "Open it" }).count(), 0, "it is nowhere");
    await page.getByRole("button", { name: "I have read this" }).click();
    await page.getByRole("button", { name: "Add a requirement" }).click();
    assert.equal(await dialog(page).getByRole("textbox", { name: "Title" }).inputValue(), "SECRET-SHAPED words");
  });

  each("an empty project, one that is gone, and an address of a requirement", async (session, page) => {
    await session.open(`projects/${HARBOUR}`);
    await page.getByText("What will be true when it is done?").waitFor();
    await session.open("projects/00000000000000ff");
    await page.getByText("The board has no such project").waitFor();
    await session.open(`${AT}#${requirement(11)}`);
    await until(() => row(page, 11).evaluate((row) => row === document.activeElement), "the focus on the requirement");
    await page.keyboard.press("k");
    await until(() => row(page, 10).evaluate((row) => row === document.activeElement), "the one before");
    assert.equal(await page.getByText("This project has no such requirement").count(), 0);
    await tabTo(page, row(page, 10).getByRole("button", { name: "Say how true it is" }).or(row(page, 10).locator(".how-true")).first());
  });

  each("an address of a requirement that is not there says so, until that is read", async (session, page) => {
    await session.open(`${AT}#00000000000000ff`);
    const says = page.getByRole("alert").filter({ hasText: "This project has no such requirement" });
    await says.waitFor();
    await row(page, 1).waitFor();
    await says.getByRole("button", { name: "I have read this" }).click();
    await says.waitFor({ state: "detached" });
    // An address typed over this one, with a filter on, and then one that is not there.
    await page.getByRole("button", { name: /not yet$/ }).click();
    await row(page, 1).waitFor({ state: "detached" });
    await page.evaluate((id) => void (location.hash = id), requirement(1));
    await until(() => row(page, 1).evaluate((row) => row === document.activeElement).catch(() => false), "the focus on the one that was left out");
    await page.evaluate(() => void (location.hash = "00000000000000fe"));
    await says.waitFor();
    await page.evaluate(() => void (location.hash = "comments"));
    await says.waitFor({ state: "detached" });
    // Whoever goes on at once is not brought back.
    const told = await page.evaluate(async ([to, on]) => {
      const heard = new Promise((heard) => addEventListener("hashchange", heard, { once: true }));
      location.hash = to!;
      document.getElementById(on!)!.focus();
      await heard;
      await new Promise((later) => setTimeout(later, 100));
      return document.activeElement!.id;
    }, [requirement(2), requirement(5)]);
    assert.equal(told, requirement(5));
    await session.open(AT);
    await row(page, 1).waitFor();
    assert.equal(await says.count(), 0, "an address that names none");
  });

  // Beside somebody else

  const theirs = (session: Session, act: Parameters<ReturnType<Session["board"]>["act"]>[1]) => {
    const board = session.board();
    return board.act(`theirs ${Math.random()}`, act, { person: board.people[1]! });
  };
  const has = (at: Locator, words: string): Promise<boolean> => at.evaluate((element, words) => element.matches(":focus") && (element as HTMLTextAreaElement).value === words, words);
  /** Whether the row, or something in it, has the focus. */
  const isIn = (at: Locator): Promise<boolean> => at.evaluate((row) => row.contains(document.activeElement));

  each("nobody loses the box they are writing in, whatever is answered or said meanwhile", async (session, page) => {
    await session.open(AT);
    const answer = hold(session);
    await page.getByRole("button", { name: "Add a requirement" }).click();
    await page.keyboard.type("Written on at once");
    await page.keyboard.press("ControlOrMeta+Enter");
    const mine = page.getByRole("group", { name: /Written on at once/ });
    await mine.focus();
    await page.keyboard.press("m");
    await page.keyboard.type("Zebras ");
    const box = mine.getByRole("textbox", { name: /^Comment on/ });
    answer();
    await until(() => project(session).requirements.length === 13, "it on the board");
    await mine.getByRole("link", { name: "R13", exact: true }).waitFor();
    await page.keyboard.type("zigzag");
    assert.ok(await has(box, "Zebras zigzag"), "the comment goes on");
    await page.keyboard.press("ControlOrMeta+Enter");
    // Under another heading, and out of what is filtered.
    await page.getByRole("button", { name: "3 not yet" }).click();
    await row(page, 7).focus();
    await page.keyboard.press("m");
    const comment = row(page, 7).getByRole("textbox", { name: "Comment on R7" });
    await page.keyboard.type("One ");
    theirs(session, { do: "place-requirement", id: requirement(7), heading: "Notes" });
    theirs(session, { do: "mark-requirement", id: requirement(7), is: "holds" });
    await row(page, 7).locator(".how-true").getByText("Holds").waitFor();
    await page.keyboard.type("two");
    assert.ok(await has(comment, "One two"), "the comment goes on under its new heading");
  });

  each("a text that is being written when somebody says that it holds goes on, and is asked about then", async (session, page) => {
    await session.open(AT);
    await row(page, 3).focus();
    await page.keyboard.press("e");
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("Written ");
    theirs(session, { do: "mark-requirement", id: requirement(3), is: "holds" });
    await row(page, 3).getByText("Holds").waitFor();
    await page.keyboard.type("to its end");
    assert.ok(await has(row(page, 3).getByRole("textbox", { name: "Title of R3" }), "Written to its end"));
    await page.keyboard.press("Escape");
    await row(page, 3).getByText("What you wrote is not on the board yet.").waitFor();
    await row(page, 3).getByRole("button", { name: "Look at your text" }).click();
    assert.equal(await dialog(page).getByRole("textbox", { name: "Title" }).inputValue(), "Written to its end");
    await dialog(page).getByRole("button", { name: "The same, in other words" }).click();
    await until(() => there(session, 3).title.text === "Written to its end", "it on the board");
    assert.equal(session.server.asked.get("act"), 1, "nothing is sent before it is said what is another");
    assert.equal(await row(page, 3).getByText("What you wrote").count(), 0);
  });

  each("two texts of one that holds are both shown, and each can be used", async (session, page) => {
    await session.open(AT);
    for (const nth of [1, 2]) {
      await row(page, nth).focus();
      await page.keyboard.press("e");
      await dialog(page).getByRole("textbox", { name: "Title" }).fill(`Mine of ${nth}`);
      theirs(session, { do: "edit-requirement", id: requirement(nth), title: { was: there(session, nth).title.text, is: `Theirs of ${nth}` }, wording: true });
      await page.getByRole("heading", { name: `Theirs of ${nth}`, includeHidden: true }).waitFor();
      await dialog(page).getByRole("button", { name: nth === 1 ? "The same, in other words" : /^Something else/ }).click();
      await dialog(page).getByRole("heading", { name: /^Two texts for/ }).waitFor();
      assert.equal(there(session, nth).title.text, `Theirs of ${nth}`);
      await dialog(page).locator("[data-theirs]").getByText(`Theirs of ${nth}`, { exact: true }).waitFor();
      await dialog(page).getByRole("button", { name: "Use mine" }).click();
      await page.getByRole("heading", { name: `Mine of ${nth}` }).waitFor();
    }
    await until(() => there(session, 1).title.text === "Mine of 1" && project(session).requirements.length === 13, "one reworded, and another in the other's place");
    assert.equal(there(session, 2).title.text, "Theirs of 2");
    // One that is said to hold while both texts are shown asks what is another in it.
    await page.getByRole("heading", { name: there(session, 4).title.text }).click();
    await page.getByRole("textbox", { name: "Title of R4" }).fill("Mine of 4");
    theirs(session, { do: "edit-requirement", id: requirement(4), title: { was: there(session, 4).title.text, is: "Theirs of 4" } });
    await page.getByText("Somebody has changed this while you write").waitFor();
    await page.keyboard.press("Escape");
    await dialog(page).getByRole("heading", { name: /^Two texts for/ }).waitFor();
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "holds" });
    await dialog(page).getByRole("button", { name: "Use mine: the same, in other words" }).click();
    await until(() => there(session, 4).title.text === "Mine of 4", "mine, in other words");
  });

  each("the page opens on what it must do, and its two texts are folded until somebody opens them", async (session, page) => {
    await session.open(AT);
    const [is, not] = [fold(page, "What it is for"), fold(page, "What it is not to do")];
    const text = page.getByRole("button", { name: "Edit: What the project is for" });
    const scope = page.getByRole("button", { name: "Edit: What it is not to do" });
    const heading = page.getByRole("heading", { name: "What it is not to do" });
    const open = async () => [await is.getAttribute("aria-expanded"), await not.getAttribute("aria-expanded"), await text.count(), await scope.count(), await heading.count()];
    await is.waitFor();
    assert.deepEqual(await open(), ["false", "false", 0, 0, 0]);
    await not.click();
    assert.deepEqual(await open(), ["false", "true", 0, 1, 0]);
    // With both open, the second says what it is where it begins.
    await is.focus();
    await page.keyboard.press("Enter");
    assert.deepEqual(await open(), ["true", "true", 1, 1, 1]);
    assert.ok(await is.evaluate((one) => one === document.activeElement));
    await not.click();
    assert.deepEqual(await open(), ["true", "false", 1, 0, 0]);
    // No visit remembers it.
    await page.reload();
    await is.waitFor();
    assert.deepEqual(await open(), ["false", "false", 0, 0, 0]);

    // On a phone as well, one beside the other.
    await page.setViewportSize({ width: 390, height: 844 });
    await is.click();
    assert.deepEqual(await open(), ["true", "false", 1, 0, 0]);
    await is.click();
    await not.click();
    assert.deepEqual(await open(), ["false", "true", 0, 1, 0]);
    await not.click();
    await page.setViewportSize({ width: 1280, height: 800 });

    // Two texts that were written at once wait for somebody, and stay in sight when that is settled.
    session.board().besides(`projects/${LANTERN}`, "text", "What Sam wrote.", { person: session.board().people[1]! });
    await page.getByRole("button", { name: /^See both/ }).click();
    assert.deepEqual(await open(), ["true", "false", 1, 0, 0]);
    await dialog(page).getByRole("button", { name: /^Keep the text of / }).first().click();
    await page.getByRole("button", { name: /^See both/ }).waitFor({ state: "detached" });
    assert.deepEqual(await open(), ["true", "false", 1, 0, 0]);

    // What is dropped says so above them, with the way back.
    await is.click();
    theirs(session, { do: "drop-project", id: LANTERN, dropped: true });
    await page.getByText("This project is dropped.").waitFor();
    // No list of the projects has it, and the page is the one place that says its name.
    await page.locator(".crumbs").getByRole("link", { name: "Lantern", exact: true }).waitFor();
    assert.match(await page.title(), /^Lantern · /);
    assert.deepEqual(await open(), ["false", "false", 0, 0, 0]);
    await page.getByRole("button", { name: "Take it up again" }).click();
    await until(() => !project(session).dropped, "taken up again");
  });

  each("a project with no requirement yet shows what it is for, and a refused text of it stays in sight", async (session, page) => {
    const { project: id } = session.board().act("made", { do: "add-project", name: "Jetty" }, { person: session.board().people[1]! }) as { project: string };
    await session.open(`projects/${id}`);
    await page.getByText("Nobody has written yet what it is for.").waitFor();
    assert.equal(await fold(page, "What it is not to do").getAttribute("aria-expanded"), "false");
    await session.open(AT);
    await fold(page, "What it is for").click();
    await page.getByRole("button", { name: "Edit: What the project is for" }).click();
    await page.getByRole("textbox", { name: "What the project is for" }).fill("Refused words");
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await page.keyboard.press("Escape");
    await page.getByText("This is not on the board. Not like this.").waitFor();
    session.server.switches.refuse = undefined;
    await page.reload();
    assert.equal(await page.getByRole("textbox", { name: "What the project is for" }).inputValue(), "Refused words");
    assert.equal(await fold(page, "What it is for").getAttribute("aria-expanded"), "true");
  });

  each("a name that is typed and not sent can be gone on with or let go", async (session, page) => {
    await session.open(AT);
    const name = await renames(page);
    await name.fill("Half a na");
    // Whoever comes back to it from another window goes on where they were.
    await name.evaluate((box: HTMLInputElement) => (box.setSelectionRange(9, 9), box.blur(), box.focus()));
    await page.keyboard.type("me");
    assert.equal(await name.inputValue(), "Half a name");
    await page.keyboard.press("Escape");
    const says = page.getByText("The name “Half a name” is not on the board.");
    await says.waitFor();
    await page.getByText("The project is called “Lantern”.").waitFor();
    // Somebody else gives it that very name, and then the old one again.
    theirs(session, { do: "rename-project", id: LANTERN, name: "Half a name" });
    await says.waitFor({ state: "detached" });
    theirs(session, { do: "rename-project", id: LANTERN, name: "Lantern" });
    await page.getByRole("button", { name: "Let go of it" }).click();
    await says.waitFor({ state: "detached" });
    assert.ok(await page.evaluate(() => document.activeElement!.matches(".of-project")));
    assert.equal(await (await renames(page)).inputValue(), "Lantern");
    // One that is typed over a name that is put back goes on from that one.
    await page.keyboard.type("Lamp");
    await page.keyboard.press("Enter");
    await until(() => project(session).name === "Lamp", "the name on the board");
    await (await renames(page)).fill("Torch");
    await page.keyboard.press("Escape");
    await page.keyboard.press("z");
    await until(() => project(session).name === "Lantern", "the name put back");
    await page.getByRole("button", { name: "Go on with it" }).click();
    await page.keyboard.press("Enter");
    await until(() => project(session).name === "Torch", "the new name on the board");
  });

  each("on a phone a command that is chosen from the side bar has the page before it", async (session, page) => {
    await page.setViewportSize({ width: 390, height: 780 });
    await session.open(AT);
    const side = page.locator(".side");
    const menu = async () => {
      await page.getByRole("button", { name: "Where to go" }).click();
      await side.getByRole("button", { name: /Kim Ortiz/ }).click();
      await page.getByRole("button", { name: /^Commands/ }).click();
    };
    await menu();
    await dialog(page).getByRole("option", { name: "Rename the project" }).click();
    await dialog(page).getByLabel("What is it called?").fill("Lamp");
    await side.waitFor({ state: "hidden" });
    await page.keyboard.press("Enter");
    await page.locator(".crumbs").getByText("Lamp").waitFor();
    assert.equal(await page.evaluate(() => document.activeElement!.id), "main");
    await menu();
    await dialog(page).getByRole("option", { name: "Drop the project" }).click();
    await page.getByText("This project is dropped.").waitFor();
    await side.waitFor({ state: "hidden" });
    // Whoever chooses nothing is where they were.
    await menu();
    await page.keyboard.press("Escape");
    assert.ok(await side.isVisible());
  });

  each("a fold that somebody writes in stays open, though its button was pressed", async (session, page) => {
    await session.open(AT);
    await fold(page, "What it is for").click();
    await page.getByRole("button", { name: "Edit: What the project is for" }).click();
    const box = page.getByRole("textbox", { name: "What the project is for" });
    await box.fill("Refused words");
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await page.keyboard.press("Escape");
    await page.getByText("This is not on the board. Not like this.").waitFor();
    session.server.switches.refuse = undefined;
    await fold(page, "What it is for").click();
    await box.fill("Mended words");
    // Their window is left, and what they wrote so far is kept.
    await page.evaluate(() => dispatchEvent(new Event("pagehide")));
    await until(() => project(session).text!.text === "Mended words", "the text on the board");
    assert.ok(await box.evaluate((one) => one === document.activeElement));
    await page.keyboard.press("Escape");
    await fold(page, "What it is for").click();
    assert.equal(await fold(page, "What it is for").getAttribute("aria-expanded"), "false");
  });

  each("a new name of a dropped project meets somebody else's as well", async (session, page) => {
    theirs(session, { do: "drop-project", id: LANTERN, dropped: true });
    await session.open(AT);
    await (await renames(page)).fill("Mine");
    theirs(session, { do: "rename-project", id: LANTERN, name: "Theirs" });
    await page.locator(".crumbs").getByRole("link", { name: "Theirs" }).waitFor({ state: "attached" });
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("heading", { name: "Two texts for the project Theirs" }).waitFor();
    assert.equal(project(session).name, "Theirs");
  });

  each("a new name of the project meets somebody else's", async (session, page) => {
    await session.open(AT);
    const name = await renames(page);
    await name.fill("Mine");
    theirs(session, { do: "rename-project", id: LANTERN, name: "Theirs" });
    await page.getByRole("heading", { level: 1, name: "Theirs", includeHidden: true }).waitFor({ state: "attached" });
    assert.equal(await name.inputValue(), "Mine");
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("heading", { name: "Two texts for the project Theirs" }).waitFor();
    assert.equal(project(session).name, "Theirs");
    await dialog(page).getByRole("button", { name: "Use mine" }).click();
    await until(() => project(session).name === "Mine", "mine on the board");
  });

  each("the focus stays with the requirement that something was done on", async (session, page) => {
    await session.open(AT);
    const yes = row(page, 5).getByRole("button", { name: "Yes, it is still so" });
    await yes.focus();
    await page.keyboard.press("Enter");
    await yes.waitFor({ state: "detached" });
    assert.ok(await isIn(row(page, 5)), "after an answer");
    await page.keyboard.press("t");
    await page.keyboard.type("On a phone");
    await page.keyboard.press("Enter");
    await until(() => there(session, 5).heading === "On a phone", "the other heading");
    assert.ok(await isIn(row(page, 5)), "after another heading");
    // One that leaves what is filtered stays until somebody goes elsewhere.
    await page.getByRole("button", { name: /not yet$/ }).click();
    await row(page, 7).focus();
    await page.keyboard.press("s");
    await pick(dialog(page).getByRole("radio", { name: /^It holds/ }));
    await page.keyboard.press("ControlOrMeta+Enter");
    await until(() => there(session, 7).reads === "holds", "the mark");
    assert.ok(await isIn(row(page, 7)), "after a mark");
    // The doubt that somebody else answers goes with its button.
    await page.getByRole("button", { name: /not yet$/ }).click();
    theirs(session, { do: "breaks", id: session.some(({ in_project }) => !in_project).id, add: [requirement(2)], remove: [] });
    const still = row(page, 2).getByRole("button", { name: "Yes, it is still so" });
    await still.focus();
    theirs(session, { do: "same-requirement", id: requirement(2) });
    await still.waitFor({ state: "detached" });
    assert.ok(await isIn(row(page, 2)), "after somebody else's answer");
  });

  each("an answer that was given in error is taken back, at once or later, and what goes with it is said first", async (session, page) => {
    await session.open(AT);
    const goal = there(session, 2).served_by!.find(({ stands }) => stands === "lists")!;
    theirs(session, { do: "mark-requirement", id: requirement(2), is: "holds" });
    theirs(session, { do: "state", id: goal.id, is: "dropped" });
    const still = row(page, 2).getByRole("button", { name: "Yes, it is still so" });
    await still.click();
    await still.waitFor({ state: "detached" });
    // At once, with the key that undoes everything else.
    await page.getByRole("status").getByRole("button", { name: /^Undo/ }).click();
    await still.waitFor();
    await page.getByText("The answer on R2 is taken back").waitFor();
    assert.equal(there(session, 2).same, undefined);
    // Later, out of what one can do with it.
    await still.click();
    await until(() => !!there(session, 2).same, "the answer");
    await row(page, 2).focus();
    await page.keyboard.press("Shift+Z");
    const answers = dialog(page).getByRole("listitem");
    assert.equal(await answers.count(), 2);
    assert.match(await answers.nth(0).innerText(), /^That it is still so\s+said by Kim Ortiz on /);
    assert.match(await answers.nth(1).innerText(), /^That it holds\s+said by .* With it goes every “still so” said of it, the last by Kim Ortiz on /);
    await answers.nth(1).getByRole("button", { name: "Take it back: that it holds" }).click();
    await dialog(page).waitFor({ state: "detached" });
    await page.getByText(/^With the answer on R2 goes what was said over it: that it is still so, by Kim Ortiz on /).waitFor();
    await until(() => !there(session, 2).same, "both gone");
    assert.ok(await isIn(row(page, 2)), "the place is kept");
    // Where nobody has answered there is nothing to take back.
    assert.equal(there(session, 4).reads, "unsaid");
    await row(page, 4).focus();
    await page.keyboard.press("Shift+Z");
    await page.keyboard.press("Shift+?");
    await dialog(page).getByRole("heading").first().waitFor();
    assert.equal(await dialog(page).getByText(/^Take an answer/).count(), 0);
  });

  each("an answer in words that was taken back before the server heard of it is taken back by the next page too", async (session, page) => {
    await session.open(AT);
    const { reads, mark } = there(session, 3);
    session.server.switches.failing.set("act", { code: "unavailable", message: "The server is moving.", retryable: true });
    await row(page, 3).focus();
    await page.keyboard.press("s");
    await pick(dialog(page).getByRole("radio", { name: /^In part/ }));
    await dialog(page).getByLabel("What it does", { exact: true }).fill("The one.");
    await dialog(page).getByLabel("What it does not").fill("The other.");
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await page.getByRole("status").getByRole("button", { name: /^Undo/ }).click();
    await page.getByText("The answer on R3 is taken back").waitFor();
    const acts: string[] = [];
    // A page that was closed goes on for a moment, and would send both itself: the server answers again once that one has let its lock go.
    const next = await session.context.newPage();
    await next.goto(`${session.server.address}/app/licences.txt`);
    const held = () => next.evaluate(async () => (await navigator.locks.query()).held!.filter(({ name }) => name!.startsWith("brigade-drafts ")).length);
    assert.equal(await held(), 1);
    await page.close();
    await until(async () => (await held()) === 0, "the closed page is gone");
    session.server.switches.failing.delete("act");
    next.on("request", (request) => request.url().endsWith("/app/api/act") && acts.push(JSON.parse(request.postData()!).act.do));
    await session.open(AT, undefined, next);
    await until(() => acts.length === 2, "both, in their order");
    assert.deepEqual(acts, ["mark-requirement", "take-back-mark"]);
    await until(() => next.evaluate(() => !Object.keys(localStorage).some((name) => name.startsWith("brigade-drafts "))), "nothing left to send");
    assert.deepEqual([there(session, 3).reads, there(session, 3).mark], [reads, mark]);
  });

  each("whoever is about to take an answer back keeps that one, whatever is said meanwhile", async (session, page) => {
    const goal = there(session, 2).served_by!.find(({ stands }) => stands === "lists")!;
    theirs(session, { do: "mark-requirement", id: requirement(2), is: "holds" });
    theirs(session, { do: "state", id: goal.id, is: "dropped" });
    await session.open(AT);
    await row(page, 2).getByRole("button", { name: "Yes, it is still so" }).waitFor();
    await row(page, 2).focus();
    await page.keyboard.press("Shift+Z");
    const mine = dialog(page).getByRole("button", { name: "Take it back: that it holds" });
    await until(() => mine.evaluate((button) => button === document.activeElement), "the focus on the first");
    theirs(session, { do: "same-requirement", id: requirement(2) });
    await dialog(page).getByRole("button", { name: "Take it back: that it is still so" }).waitFor();
    assert.ok(await mine.evaluate((button) => button === document.activeElement), "it is still there");
  });

  each("whoever is about to take back an answer that somebody else takes back first is told so, and takes no other one back", async (session, page) => {
    const isAt = (at: Locator) => until(() => at.evaluate((one) => one === document.activeElement), "the focus there");
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "holds" });
    await session.open(AT);
    await row(page, 4).focus();
    await page.keyboard.press("Shift+Z");
    await isAt(dialog(page).getByRole("button", { name: "Take it back: that it holds" }));
    // It was the only one.
    theirs(session, { do: "take-back-mark", id: requirement(4), version: there(session, 4).mark!.version });
    await dialog(page).waitFor({ state: "detached" });
    await page.getByRole("status").getByText("dana has already taken the answer on R4 back.").waitFor();
    await isAt(row(page, 4));
    // There is another one, and the key that was meant for the first does nothing to it.
    theirs(session, { do: "mark-requirement", id: requirement(2), is: "holds" });
    theirs(session, { do: "state", id: there(session, 2).served_by!.find(({ stands }) => stands === "lists")!.id, is: "dropped" });
    theirs(session, { do: "same-requirement", id: requirement(2) });
    await row(page, 2).getByText(/; still so on /).waitFor();
    await row(page, 2).focus();
    await page.keyboard.press("Shift+Z");
    await isAt(dialog(page).getByRole("button", { name: "Take it back: that it is still so" }));
    theirs(session, { do: "take-back-mark", id: requirement(2), version: there(session, 2).same!.version! });
    await dialog(page).getByText("This has changed since you opened it. It stands like this now.").waitFor();
    await isAt(dialog(page).getByRole("button", { name: "Leave it" }));
    const sent = session.server.asked.get("act") ?? 0;
    await page.keyboard.press("Enter");
    await dialog(page).waitFor({ state: "detached" });
    await isAt(row(page, 2));
    assert.equal(session.server.asked.get("act") ?? 0, sent, "nothing is sent");
    assert.equal(there(session, 2).mark?.is, "holds");
  });

  each("whoever takes back their own answer before the server has it is told of nobody else, and takes no other one back", async (session, page) => {
    const back = (what: string) => dialog(page).getByRole("button", { name: `Take it back: that it ${what}` });
    const isAt = (at: Locator) => at.evaluate((button) => button === document.activeElement);
    const leave = dialog(page).getByRole("button", { name: "Leave it" });
    const changed = dialog(page).getByText("This has changed since you opened it. It stands like this now.");
    const sent: string[] = [];
    page.on("request", (request) => sent.push(request.url().replace(/^.*\/app\/api\//, "")));
    // While this is held, the page is not read again, whatever the board tells of.
    let isHeld = Promise.resolve();
    await page.route("**/app/api/project", async (route) => (await isHeld, route.continue()));
    const holdReads = (): (() => void) => {
      let read = () => {};
      isHeld = new Promise<void>((over) => (read = over));
      return read;
    };
    /** Lets the server answer, and waits until the page has that. */
    const answered = async (go: () => void) => {
      const answer = page.waitForResponse("**/app/api/act");
      go();
      await (await answer).finished();
    };
    const count = (name: string) => sent.filter((one) => one === name).length;
    const no = { code: "invalid_input", message: "Not like this.", retryable: false } as const;
    /** Says how it is, with the server's answer kept back, and opens the box for taking that back. */
    const sayAndDoubt = async (choose: () => Promise<void>, what: string): Promise<() => void> => {
      const go = hold(session);
      await row(page, 4).focus();
      await page.keyboard.press("s");
      await choose();
      await dialog(page).getByRole("button", { name: "Say so" }).click();
      await dialog(page).waitFor({ state: "detached" });
      await row(page, 4).focus();
      await page.keyboard.press("Shift+Z");
      await until(() => isAt(back(what)), "the focus on it");
      return go;
    };
    const holds = () => pick(dialog(page).getByRole("radio", { name: /^It holds/ }));
    const inPart = async () => {
      await pick(dialog(page).getByRole("radio", { name: /^In part/ }));
      await dialog(page).getByLabel(/^What it does(?! not)/).fill("Other words.");
    };
    const refused = page.getByRole("alert").getByText("This was not done. Not like this.");
    const isRead = async () => {
      await refused.first().waitFor();
      await page.getByRole("button", { name: "I have read this" }).click();
    };
    // Somebody took another answer on it back, a while ago.
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "holds" });
    theirs(session, { do: "take-back-mark", id: requirement(4), version: there(session, 4).mark!.version });
    await session.open(AT);

    // It is refused, and there was no other: nobody took it back, and nobody is asked who did.
    session.server.switches.refuse = no;
    (await sayAndDoubt(holds, "holds"))();
    await dialog(page).waitFor({ state: "detached" });
    await isRead();
    session.server.switches.refuse = undefined;
    assert.equal(count("requirement"), 0);

    // It is answered before the page is read again: it is the same one, and the key that was meant for it is still on it.
    let read = holdReads();
    await answered(await sayAndDoubt(holds, "holds"));
    theirs(session, { do: "comment-requirement", id: requirement(4), text: "Seen." });
    read();
    await row(page, 4).getByText("1 comment").waitFor();
    assert.ok(await isAt(back("holds")), "the focus is where it was");
    assert.equal(await changed.count(), 0);
    await page.keyboard.press("Enter");
    await until(() => there(session, 4).reads === "unsaid", "it is taken back");
    await dialog(page).waitFor({ state: "detached" });

    // The board tells of it before the answer comes: whether it is the same one is not known, so the key does nothing.
    read = holdReads();
    const go = await sayAndDoubt(holds, "holds");
    read();
    await changed.waitFor();
    assert.ok(await isAt(leave), "nothing is taken back by the key");
    await page.keyboard.press("Enter");
    await dialog(page).waitFor({ state: "detached" });
    await answered(go);

    // It is refused, and the one before it, which is their own as well, stands again: the key does nothing to that one.
    const mine = session.board();
    mine.act("mine 1", { do: "mark-requirement", id: requirement(4), is: "in_part", does: "The first words.", does_not: "The rest." }, { person: mine.people[0]! });
    await row(page, 4).getByText("The first words.").waitFor();
    session.server.switches.refuse = no;
    (await sayAndDoubt(inPart, "holds in part"))();
    await changed.waitFor();
    assert.ok(await isAt(leave), "nothing is taken back by the key");
    const acts = count("act");
    await page.keyboard.press("Enter");
    await dialog(page).waitFor({ state: "detached" });
    await isRead();
    assert.equal(count("act"), acts);
    assert.equal(there(session, 4).mark?.does, "The first words.");
    assert.equal(count("requirement"), 0);
  });

  each("what was decided stands under what it is about, and a press goes to where it stands in whole", async (session, page) => {
    const kim = session.board().people[0]!;
    await session.open(AT);
    const work = [...session.board().held.values()].map(({ whole }) => whole).find(({ in_project, kind, stands }) => in_project === LANTERN && !kind && stands === "lists")!;
    const decide = (place: string, question: string, more: { answer?: string; given?: string; of?: { person_id: string } }) => theirs(session, { do: "add-decision", in: place, question, ...more }).decision!;
    theirs(session, { do: "serves", id: work.id, add: [requirement(4)], remove: [] });
    decide(`requirements/${requirement(4)}`, "Who may book?", { answer: "Anybody.", given: "2026-12-01" });
    decide(`items/${work.id}`, "Which day first?", { answer: "Arrival." });
    decide(`projects/${LANTERN}`, "Do we take payments?", { answer: "Not this year." });
    const four = row(page, 4);
    const line = four.getByRole("button", { name: /^Anybody\. Decided by dana on .*1.* · Who may book\?$/ });
    await line.waitFor();
    // It opens where it is, with the focus on the whole of it.
    await line.click();
    await until(() => page.evaluate(() => !!document.activeElement?.matches("[data-version]") && document.activeElement.textContent!.includes("Who may book?")), "the focus on the decision");
    assert.notEqual(await page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle), "none", "it is seen which one was meant");
    // One that comes while the page is open is there, and a question that is asked says of whom.
    const asked = decide(`requirements/${requirement(4)}`, "Is it kept?", { of: { person_id: kim.id } });
    await four.getByRole("button", { name: `Is it kept? Asked of ${kim.name}` }).waitFor();
    theirs(session, { do: "answer-decision", in: `requirements/${requirement(4)}`, version: asked, answer: "For an hour." });
    await four.getByRole("button", { name: /^For an hour\. Decided by dana on .* · Is it kept\?$/ }).waitFor();
    // What was decided in the work is counted, and led to. A question that waits there is none of it.
    decide(`items/${work.id}`, "Which day last?", { of: { person_id: kim.id } });
    await four.getByRole("link", { name: new RegExp(`^1 decision on ${work.number}$`) }).waitFor();
    // What changed tells each with whose word it is, and a decision is no comment.
    const changed = page.getByRole("region", { name: "What changed", exact: true });
    const all = changed.getByRole("button", { name: /^Show all/ });
    if (await all.count()) await all.click();
    await changed.getByRole("link", { name: /“Not this year\.” was decided on the project Decided by dana on/ }).waitFor();
    assert.equal(await changed.getByText("commented on the project").filter({ hasText: "payments" }).count(), 0);
    await changed.getByRole("link", { name: /“For an hour\.” was answered on R4 Decided by dana/ }).click();
    await until(() => isIn(four), "the focus on what it is about");
    // One on work that serves nothing is told of as well.
    const idle = [...session.board().held.values()].map(({ whole }) => whole).find(({ id, in_project, kind, serves }) => id !== work.id && in_project === LANTERN && !kind && !serves?.length)!;
    decide(`items/${idle.id}`, "In which hall?", { answer: "The small one." });
    await changed.getByRole("link", { name: new RegExp(`“The small one\\.” was decided on ${idle.number}`) }).waitFor();
    assert.equal(await four.getByRole("link", { name: new RegExp(`^1 decision on ${work.number}$`) }).count(), 1, "the page has heard of the question by now");
    // A comment on a requirement leads there.
    theirs(session, { do: "comment-requirement", id: requirement(2), text: "Read this again." });
    await changed.getByRole("link", { name: /^R2 has a new comment dana/ }).click();
    await until(() => isIn(row(page, 2)), "the focus on what the comment is on");
    // The next ones are in that line, which keeps the focus.
    await changed.getByRole("link", { name: /^R2 has a new comment dana/ }).focus();
    for (const text of ["And this.", "And that."]) theirs(session, { do: "comment-requirement", id: requirement(2), text });
    await changed.getByRole("link", { name: /^R2 has 3 new comments dana/ }).waitFor();
    assert.match(await page.evaluate(() => document.activeElement!.textContent!), /^R2 has 3 new comments/);
    // One that was taken back is a line no more.
    const { version } = there(session, 4).decisions![0]!;
    theirs(session, { do: "take-back-decision", in: `requirements/${requirement(4)}`, version });
    await four.getByRole("button", { name: /^Anybody/ }).waitFor({ state: "detached" });
  });

  each("a decision that was pressed gets the focus however late or far up it is, and takes it from nobody who went on", async (session, page) => {
    const on = `requirements/${requirement(4)}`;
    theirs(session, { do: "add-decision", in: on, question: "Who may book?", answer: "Anybody." });
    for (let nth = 0; nth < 45; nth++) theirs(session, { do: "comment-requirement", id: requirement(4), text: `Word ${nth}` });
    await session.open(AT);
    const four = row(page, 4);
    const onIt = () => page.evaluate(() => !!document.activeElement?.matches("[data-version]") && document.activeElement.textContent!.includes("Who may book?"));
    let go = () => {};
    const held = new Promise<void>((done) => (go = done));
    await page.route(/\/requirement$/, async (route) => (await held, await route.continue()));
    await four.getByRole("button", { name: /^Anybody/ }).click();
    const box = four.getByRole("textbox");
    await box.click();
    await page.keyboard.type("I am wri");
    go();
    await four.getByRole("button", { name: /before these$/ }).waitFor();
    await page.keyboard.type("ting");
    assert.equal(await box.inputValue(), "I am writing");
    // Pressed again, it is there among those that were not shown, and can be seen to have the focus.
    await four.getByRole("button", { name: /^Anybody/ }).focus();
    await page.keyboard.press("Enter");
    await until(onIt, "the focus on the decision");
    assert.notEqual(await page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle), "none");
  });

  each("a decision that stands elsewhere on the page is shown there, also when that was filtered", async (session, page) => {
    // A demand that follows from two, which stand on another requirement and on the project.
    const named: DecisionLine[] = [];
    const whole = project(session);
    session.board().projects.put({ ...whole, requirements: whole.requirements.map((one) => (one.id === requirement(4) ? { ...one, decisions: named } : one)) });
    for (const [place, question, answer] of [[`requirements/${requirement(2)}`, "Who may book?", "Anybody."], [`projects/${LANTERN}`, "Do we take payments?", "Not this year."]] as const) {
      named.push(session.board().decisions.line(place, theirs(session, { do: "add-decision", in: place, question, answer }).decision!)!);
    }
    assert.deepEqual([there(session, 4).reads, there(session, 2).reads === "unsaid"], ["unsaid", false]);
    await session.open(AT);
    const isOn = (words: string) => until(() => page.evaluate((words) => !!document.activeElement?.matches("[data-version]") && document.activeElement.textContent!.includes(words), words), "the focus on the decision");
    await page.getByRole("group", { name: "Show only" }).getByRole("button", { name: /not said/ }).click();
    await row(page, 2).waitFor({ state: "detached" });
    await row(page, 4).getByRole("button", { name: /^Anybody\. Decided by dana/ }).click();
    await isOn("Who may book?");
    assert.ok(await isIn(row(page, 2)));
    await row(page, 4).getByRole("button", { name: /^Not this year\. Decided by dana/ }).click();
    await isOn("Do we take payments?");
  });

  each("a letter that is held opens a box and is not written in it", async (session, page) => {
    await session.open(AT);
    await page.keyboard.down("c");
    const title = dialog(page).getByLabel("Title");
    await until(() => title.evaluate((box) => box === document.activeElement), "the focus in the title");
    for (let nth = 0; nth < 3; nth++) await page.keyboard.down("c");
    await page.keyboard.up("c");
    assert.equal(await title.inputValue(), "");
    // One that is held where it went down is written.
    for (let nth = 0; nth < 3; nth++) await page.keyboard.down("o");
    await page.keyboard.up("o");
    assert.equal(await title.inputValue(), "ooo");
  });

  each("an answer that comes while a question has the focus leaves the focus there", async (session, page) => {
    const on = `requirements/${requirement(4)}`;
    const ask = (question: string) => {
      theirs(session, { do: "add-decision", in: on, question, of: { person_id: session.board().people[1]!.id } });
      return there(session, 4).decisions!.find((one) => one.question === question)!.version;
    };
    const [one, two] = [ask("Who may book?"), ask("Who may cancel?")];
    const answer = (version: string, text: string) => theirs(session, { do: "answer-decision", in: on, version, answer: text });
    await session.open(AT);
    const line = row(page, 4).getByRole("button", { name: /Who may book/ });
    await line.focus();
    answer(one, "Anybody.");
    await row(page, 4).getByRole("button", { name: /^Anybody/ }).waitFor();
    assert.match(await page.evaluate(() => document.activeElement!.textContent!), /^Anybody\..*Who may book\?$/);
    await row(page, 4).getByRole("button", { name: /Who may cancel/ }).click();
    const at = () => page.evaluate(() => document.activeElement?.getAttribute("data-version"));
    await until(async () => (await at()) === two, "the focus on the question");
    answer(two, "Whoever booked.");
    await row(page, 4).locator("[data-version]").getByText("Whoever booked.").first().waitFor();
    assert.equal(await at(), two);
  });

  each("a question on a requirement and on a project keeps the focus when somebody else answers it", async (session, page) => {
    const you = session.board().people[0]!.id;
    for (const [on, field] of [[`requirements/${requirement(4)}`, "Who may book?"], [`projects/${LANTERN}`, "Who may sail?"]] as const) {
      theirs(session, { do: "add-decision", in: on, question: field, of: { person_id: you } });
      await session.open(AT);
      const one = page.locator(".comment").filter({ hasText: field });
      const opens = on.startsWith("req") ? row(page, 4).getByRole("button", { name: new RegExp(field.slice(0, -1)) }) : page.getByRole("button", { name: /comment/i }).first();
      if (!(await one.first().isVisible())) await opens.click();
      const answer = one.getByRole("button", { name: "Answer it" });
      await answer.focus();
      const version = (await one.getAttribute("data-version"))!;
      theirs(session, { do: "answer-decision", in: on, version, answer: "Anybody." });
      await answer.waitFor({ state: "detached" });
      await until(() => page.evaluate((version) => (document.activeElement as HTMLElement).dataset.version === version, version), `the focus on the question of ${on}`);
      await until(async () => (await page.locator("p.said[role=status]").allTextContents()).join("").includes("answered this question."), "who it was");
    }
  });

  each("a key that is held presses nothing behind the dialog that it closed, and writes nothing in the one that it opened", async (session, page) => {
    const hold = async () => {
      for (let nth = 0; nth < 5; nth++) await page.keyboard.down("Enter");
      await page.waitForTimeout(200);
      for (let nth = 0; nth < 3; nth++) await page.keyboard.down("Enter");
      await page.keyboard.up("Enter");
    };
    theirs(session, { do: "mark-requirement", id: requirement(2), is: "holds" });
    theirs(session, { do: "state", id: there(session, 2).served_by!.find(({ stands }) => stands === "lists")!.id, is: "dropped" });
    await session.open(AT);
    const still = row(page, 2).getByRole("button", { name: "Yes, it is still so" });
    await still.focus();
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("Dark or light");
    await hold();
    await dialog(page).waitFor({ state: "detached" });
    await until(() => still.evaluate((button) => button === document.activeElement), "the focus back on it");
    assert.equal(session.server.asked.get("act") ?? 0, 0, "nothing is answered");
    // What is edited has the title it had.
    const title = there(session, 2).title.text;
    await row(page, 2).focus();
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("Edit it");
    await hold();
    const box = dialog(page).getByRole("textbox", { name: "Title" });
    await box.waitFor();
    assert.equal(await box.inputValue(), title);
    // There, a key that is held goes on writing.
    await dialog(page).getByRole("textbox", { name: "Text" }).focus();
    await page.keyboard.press("End");
    const had = await dialog(page).getByRole("textbox", { name: "Text" }).inputValue();
    for (let nth = 0; nth < 3; nth++) await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    assert.equal((await dialog(page).getByRole("textbox", { name: "Text" }).inputValue()).length, had.length + 3);
  });

  each("a key that is held from what opened a dialog presses nothing in it", async (session, page) => {
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "holds" });
    await session.open(AT);
    const first = dialog(page).getByRole("button", { name: "Take it back: that it holds" });
    await row(page, 4).getByRole("button", { name: /^More/ }).focus();
    await page.keyboard.press("Enter");
    await page.keyboard.type("Take an answer back");
    // The second time it goes down it was never up.
    await page.keyboard.down("Enter");
    await until(() => first.evaluate((button) => button === document.activeElement), "the focus on the first");
    for (let nth = 0; nth < 3; nth++) await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    assert.equal(await first.count(), 1, "it is open still");
    assert.equal(session.server.asked.get("act") ?? 0, 0);
    // A new press counts.
    await page.keyboard.press("Enter");
    await until(() => there(session, 4).reads === "unsaid", "it is taken back");
  });

  each("a mark that is being taken back takes along what was said over it", async (session, page) => {
    theirs(session, { do: "mark-requirement", id: requirement(2), is: "holds" });
    theirs(session, { do: "state", id: there(session, 2).served_by!.find(({ stands }) => stands === "lists")!.id, is: "dropped" });
    theirs(session, { do: "same-requirement", id: requirement(2) });
    await session.open(AT);
    await row(page, 2).getByText(/; still so on /).waitFor();
    await page.route("**/app/api/act", () => {});
    await row(page, 2).focus();
    await page.keyboard.press("Shift+Z");
    await dialog(page).getByRole("button", { name: "Take it back: that it holds" }).click();
    await dialog(page).waitFor({ state: "detached" });
    await row(page, 2).getByText("An answer is being taken back.").waitFor();
    await row(page, 2).focus();
    await page.keyboard.press("Shift+Z");
    await page.keyboard.press("Shift+?");
    await dialog(page).getByRole("heading").first().waitFor();
    assert.equal(await dialog(page).getByText(/^Take an answer/).count(), 0);
  });

  each("what was refused of a mark, a comment and a project is there again", async (session, page) => {
    const no = { code: "invalid_input", message: "Not like this.", retryable: false } as const;
    await session.open(AT);
    const refused = page.getByRole("alert").getByText("This was not done. Not like this.");
    const isRead = async () => {
      await refused.waitFor();
      await page.getByRole("button", { name: "I have read this" }).click();
    };
    await row(page, 3).focus();
    await page.keyboard.press("s");
    await pick(dialog(page).getByRole("radio", { name: /^In part/ }));
    await dialog(page).getByLabel("What it does", { exact: true }).fill("The one.");
    await dialog(page).getByLabel("What it does not").fill("The other.");
    await pick(dialog(page).getByRole("radio", { name: "another day" }));
    assert.ok(await dialog(page).getByRole("button", { name: "Say so" }).isDisabled(), "no day yet");
    await dialog(page).getByLabel(/^The day/).fill("2026-12-01");
    await pick(dialog(page).getByRole("checkbox"));
    session.server.switches.refuse = no;
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await isRead();
    await row(page, 3).focus();
    await page.keyboard.press("s");
    assert.deepEqual(await dialog(page).locator("textarea").evaluateAll((boxes) => boxes.map((box) => (box as HTMLTextAreaElement).value)), ["The one.", "The other."]);
    assert.equal(await dialog(page).getByLabel(/^The day/).inputValue(), "2026-12-01");
    const version = there(session, 3).mark!.version;
    await pick(dialog(page).getByRole("checkbox"));
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await until(() => there(session, 3).reads === "in_part", "the mark");
    assert.deepEqual([there(session, 3).mark!.since, there(session, 3).mark!.corrects], [{ date: "2026-12-01" }, version]);

    await row(page, 3).focus();
    await page.keyboard.press("m");
    await page.keyboard.type("Of the requirement");
    session.server.switches.refuse = no;
    await page.keyboard.press("ControlOrMeta+Enter");
    await isRead();
    assert.equal(await row(page, 3).getByRole("textbox", { name: "Comment on R3" }).inputValue(), "Of the requirement");
    const whole = page.getByRole("textbox", { name: "Comment on the project" });
    await whole.fill("Of the project");
    session.server.switches.refuse = no;
    await page.keyboard.press("ControlOrMeta+Enter");
    await isRead();
    assert.equal(await whole.inputValue(), "Of the project");

    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("Add a project");
    await dialog(page).getByRole("option", { name: "Add a project" }).click();
    await dialog(page).getByLabel("What is it called?").fill("Breakwater");
    session.server.switches.refuse = no;
    await page.keyboard.press("Enter");
    await isRead();
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("Add a project");
    await dialog(page).getByRole("option", { name: "Add a project" }).click();
    assert.equal(await dialog(page).getByLabel("What is it called?").inputValue(), "Breakwater");
    await page.keyboard.press("Enter");
    await page.getByRole("link", { name: "Breakwater" }).waitFor();

    // A name that was refused is in its window again, and the page says no more than that.
    await renames(page);
    await page.keyboard.type("Refused name");
    session.server.switches.refuse = no;
    await page.keyboard.press("Enter");
    await page.getByRole("alert").getByText("What you wrote is there when you rename it again.").waitFor();
    session.server.switches.refuse = undefined;
    assert.equal(await page.locator(".of-project > .is-kept").count(), 0);
    // What was told of it goes with the page, and the name does not.
    await page.reload();
    await page.getByText("The name “Refused name” is not on the board.").waitFor();
    await page.getByRole("button", { name: "Go on with it" }).click();
    assert.equal(await dialog(page).getByLabel("What is it called?").inputValue(), "Refused name");
    assert.equal(await page.getByText("The name “Refused name” is not on the board.").count(), 0);
    session.server.switches.refuse = no;
    await page.keyboard.press("Enter");
    await page.locator(".told").getByRole("button", { name: "Go on with it" }).click();
    assert.equal(await dialog(page).getByLabel("What is it called?").inputValue(), "Refused name");
    await dialog(page).getByText("Not like this.").waitFor();
    await page.keyboard.press("Enter");
    await until(() => project(session).name === "Refused name", "the name on the board");

    // What it is not to do is folded away, but not while a text of it is refused.
    await page.getByRole("button", { name: "What it is not to do" }).click();
    await page.getByRole("button", { name: "Edit: What it is not to do" }).click();
    await page.getByRole("textbox", { name: "What it is not to do" }).fill("Refused words");
    session.server.switches.refuse = no;
    await page.keyboard.press("Escape");
    await isRead();
    await page.reload();
    assert.equal(await page.getByRole("textbox", { name: "What it is not to do" }).inputValue(), "Refused words");
  });

  each("comments are read again once the server can, and one that is written is there at once", async (session, page) => {
    await session.open(AT);
    session.server.switches.failing.set("requirement", { code: "unavailable", message: "Not now.", retryable: true });
    await row(page, 1).getByRole("button", { name: /comments on R1/ }).click();
    await row(page, 1).getByText("Reading them…").waitFor();
    session.server.switches.failing.delete("requirement");
    await row(page, 1).getByText("Comment 2").waitFor();
    // Before any answer.
    const answer = hold(session);
    await row(page, 1).getByRole("textbox").fill("There at once");
    await page.keyboard.press("ControlOrMeta+Enter");
    await row(page, 1).locator(".comment").getByText("There at once").waitFor();
    await row(page, 1).getByRole("button", { name: /^3 comments/ }).waitFor();
    answer();
  });

  each("one that is added is seen whatever is filtered, and one with no label is no new one", async (session, page) => {
    const kept = (session.board().projects as unknown as { all: Map<string, { requirements: Requirement[] }> }).all.get(LANTERN)!.requirements;
    kept[7]!.label = "";
    await session.open(AT);
    assert.match(await row(page, 8).innerText(), /no label/);
    await row(page, 8).focus();
    await page.keyboard.press("s");
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "3 not yet" }).click();
    await page.getByRole("button", { name: "Add a requirement" }).click();
    await page.keyboard.type("Seen at once");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.getByRole("heading", { name: "Seen at once" }).waitFor();
    assert.equal(await page.locator("[data-requirement]").count(), 13);
  });

  each("what a finished piece of work asks is asked for as long as it is so, and not on the project's own page", async (session, page) => {
    const goal = [...session.board().held.values()].map(({ whole }) => whole).find(({ serves }) => serves?.includes(requirement(4)))!;
    const asks = page.locator(".to-say").filter({ hasText: "R4" });
    const close = async () => {
      await panel(page).getByRole("button", { name: "Close it" }).click();
      await dialog(page).getByRole("option", { name: /^Done/ }).click();
    };
    await session.open(`roadmap/${goal.id}`);
    await close();
    await asks.waitFor();
    await panel(page).focus();
    await page.keyboard.press("z");
    await asks.waitFor({ state: "detached" });
    await close();
    await asks.getByRole("button", { name: "Leave R4 for later" }).click();
    assert.equal(await asks.count(), 0);
    await panel(page).focus();
    await page.keyboard.press("z");
    await until(() => !hasEnded(session.there(goal.id)), "open again");
    await close();
    await asks.waitFor();
    // Somebody else says it before this person does.
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "does_not_hold" });
    await asks.waitFor({ state: "detached" });
    theirs(session, { do: "state", id: goal.id, is: "open" });

    // On its own page the row asks, and nothing beside it.
    await session.open(`${AT}/${goal.id}`);
    const unsaid = 8;
    theirs(session, { do: "serves", id: goal.id, add: [requirement(unsaid)], remove: [] });
    await panel(page).getByRole("button", { name: /^Serves:.*R8/ }).waitFor();
    await close();
    await row(page, unsaid).getByText("is done, and nobody has said whether this holds. Does it?").waitFor();
    assert.equal(await page.locator(".to-say").count(), 0);
    await row(page, unsaid).getByRole("button", { name: "Yes, it holds" }).click();
    await until(() => there(session, unsaid).reads === "holds", "it holds");
  });

  each("what is asked goes from every tab with its person's sign-in", async (session, page) => {
    const goal = [...session.board().held.values()].map(({ whole }) => whole).find(({ serves }) => serves?.includes(requirement(4)))!;
    await session.open(`roadmap/${goal.id}`);
    const other = await session.another();
    await session.open("home", undefined, other);
    await panel(page).getByRole("button", { name: "Close it" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await page.locator(".to-say").filter({ hasText: "R4" }).waitFor();
    await other.locator(".side .account").click();
    await other.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    assert.equal(await page.locator(".to-say").count(), 0);
  });

  each("a project is dropped and taken up again, and says what waits on whoever reads", async (session, page) => {
    const board = session.board();
    const [mine, other] = [board.people[0]!, board.people[1]!];
    await session.open("home");
    const items = [...board.held.values()].map(({ whole }) => whole).filter(({ in_project, kind, stands }) => in_project === LANTERN && !kind && stands === "lists");
    theirs(session, { do: "waits", id: items[0]!.id, on: [{ member: mine.name, member_id: mine.id, for: "the colour of the door" }] });
    theirs(session, { do: "waits", id: items[1]!.id, on: [{ member: other.name, member_id: other.id, for: "somebody else's word" }] });
    await session.open(AT);
    const waits = page.getByRole("region", { name: "Waiting on you" });
    await waits.getByText("the colour of the door").waitFor();
    assert.equal(await waits.getByText("somebody else's word").count(), 0);
    // A question says what it asks, on whatever of the project it stands.
    const asks = (place: string, question: string, of = mine) => theirs(session, { do: "add-decision", in: place, question, of: { person_id: of.id } });
    asks(`items/${items[2]!.id}`, "Which day comes first?");
    asks(`requirements/${requirement(2)}`, "Is it kept for a year?");
    asks(`projects/${LANTERN}`, "Do we take payments?");
    asks(`requirements/${requirement(2)}`, "What does Dana think?", other);
    await until(async () => (await waits.getByRole("link").count()) === 4, "the three questions");
    const [first, , onProject, needed] = await waits.getByRole("link").allInnerTexts();
    assert.match(first!, /\nasks: Which day comes first\?$/);
    assert.match(onProject!, /^Lantern\nasks: Do we take payments\?$/);
    assert.match(needed!, /\nfor: the colour of the door$/);
    await waits.getByRole("link", { name: /Is it kept for a year/ }).click();
    await until(() => isIn(row(page, 2)), "the focus on what it is about");
    theirs(session, { do: "drop-project", id: LANTERN, dropped: true });
    await page.getByText("This project is dropped.").waitFor();
    await page.getByRole("button", { name: "Take it up again" }).click();
    await until(() => !project(session).dropped, "taken up again");
    await page.getByRole("link", { name: "Lantern", exact: true }).first().waitFor();
  });

  each("a wait on a release is over when it is out, and what a release carried is off the board", async (session, page) => {
    const board = session.board();
    const { project: one } = (board.projects as unknown as { all: Map<string, { project: Project }> }).all.get(LANTERN)!;
    one.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-18" }, { id: "00000000000000a2", line: "desktop", name: "1.5" }];
    const waits = session.some(({ list, kind }) => list === "todo" && !kind);
    const carried = session.some(({ list, kind, state }) => list === "done" && !kind && state === "open");
    board.held.get(waits.id)!.whole.waits_on = [{ release: "00000000000000a2" }];
    Object.assign(board.held.get(carried.id)!.whole, { releases: ["00000000000000a1"], shipped: true });
    await session.open(`board/${waits.id}`);
    const card = page.locator(`.lists [data-id="${waits.id}"]`);
    assert.match(await card.innerText(), /Waits on desktop 1\.5 of Lantern/);
    await panel(page).getByRole("button", { name: "Waits on: desktop 1.5 of Lantern" }).waitFor();
    assert.equal(await page.locator(`.lists [data-id="${carried.id}"]`).count(), 0);
    // Something else that it waits on leaves this one written.
    await panel(page).getByRole("button", { name: /^Waits on: / }).click();
    await dialog(page).getByRole("option", { name: /desktop 1\.5 of Lantern/ }).waitFor();
    await page.keyboard.type("dana");
    await dialog(page).getByRole("option", { name: /dana/ }).click();
    await page.keyboard.type("a word");
    await page.keyboard.press("Enter");
    await until(() => session.there(waits.id).waits_on!.length === 2, "both");
    assert.deepEqual(session.there(waits.id).waits_on![0], { release: "00000000000000a2" });
    // It is dropped, which asks; and then it came out after all.
    one.releases[1]!.dropped = true;
    theirs(session, { do: "comment-project", id: LANTERN, text: "1.5 is dropped." });
    await panel(page).getByRole("note").getByText("desktop 1.5 of Lantern was dropped. Is it still needed here?").waitFor();
    // Taken off, it cannot be put back, and that is said at once.
    const waited = structuredClone(session.there(waits.id).waits_on!);
    await panel(page).getByRole("button", { name: "No, take it off" }).click();
    await until(() => session.there(waits.id).waits_on!.length === 1, "taken off");
    await page.keyboard.press("z");
    await page.getByText("That release was dropped, so nothing can wait on it again.").waitFor();
    board.held.get(waits.id)!.whole.waits_on = waited;
    theirs(session, { do: "comment", id: waits.id, text: "It waits again." });
    await panel(page).getByRole("note").waitFor();
    one.releases[1] = { ...one.releases[1]!, dropped: false, published: "2026-12-20" };
    theirs(session, { do: "comment-project", id: LANTERN, text: "1.5 is out." });
    await panel(page).getByRole("note").waitFor({ state: "detached" });
    assert.doesNotMatch(await card.innerText(), /1\.5/);
    // Its own page says why it is not on the board, and moved it is there again.
    await session.open(`board/${carried.id}`);
    await panel(page).getByRole("button", { name: "Stands: Done, and out with 1.4" }).waitFor();
    await session.open(`board/${carried.id}?state=ended&words=${carried.number}`);
    await page.locator(`#main a.ended[data-id="${carried.id}"]`).waitFor();
    await session.open(`board/${carried.id}`);
    await panel(page).focus();
    await page.keyboard.press("s");
    await dialog(page).getByRole("option", { name: /^Doing/ }).click();
    await page.locator(`.lists [data-id="${carried.id}"]`).waitFor();
  });

  each("a release that is out asks of what was said for it", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-18" }, { id: "00000000000000a2", name: "1.5" }];
    const said = { version: "7b1c22d9", is: "holds", at: "2026-12-13T09:00:00Z", by: "dana@example.com" } as const;
    one.requirements[3]!.coming = [{ ...said, since: { releases: ["00000000000000a1"] } }];
    one.requirements[7]!.coming = [{ ...said, since: { releases: ["00000000000000a2"] } }];
    await session.open(AT);
    await row(page, 4).getByText("1.4 is out. Is it so?").waitFor();
    assert.match(await row(page, 4).innerText(), /Holds with 1\.4: said for a release, not confirmed\./);
    assert.match(await row(page, 8).innerText(), /Holds with 1\.5: said for a release, not confirmed\./);
    await page.getByRole("button", { name: "2 to answer" }).waitFor();
    await row(page, 4).getByRole("button", { name: "No, say how it is" }).click();
    assert.ok(await dialog(page).getByRole("radio", { name: /^It holds/ }).isChecked());
    // An answer is of that release, or it would be asked again.
    assert.ok(await dialog(page).getByRole("radio", { name: "1.4", exact: true }).isChecked());
    await dialog(page).getByText("some of it is true").click();
    await dialog(page).getByRole("textbox", { name: "What it does", exact: true }).fill("The one.");
    await dialog(page).getByRole("textbox", { name: "What it does not", exact: true }).fill("The other.");
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await row(page, 4).getByText("1.4 is out").waitFor({ state: "detached" });
    await until(() => there(session, 4).mark?.is === "in_part", "said");
    assert.deepEqual([there(session, 4).mark!.since, there(session, 4).coming], [{ releases: ["00000000000000a1"] }, undefined]);
  });

  withEachLetters(each, "what was refused of an answer for a release is where it was written, and found again when nobody asks about that release", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    const [first] = one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-18" }];
    const need = one.requirements[3]!;
    delete need.mark;
    need.reads = "not_yet";
    need.coming = [{ version: "7b1c22d9", is: "holds", since: { releases: ["00000000000000a1"] }, at: "2026-12-13T09:00:00Z", by: "dana@example.com" }];
    await session.open(AT);
    const boxes = () => dialog(page).locator("textarea").evaluateAll((all) => all.map((box) => (box as HTMLTextAreaElement).value));
    const byKey = async () => {
      await row(page, 4).focus();
      await page.keyboard.press("s");
      await dialog(page).waitFor();
    };
    const say = async (does: string) => {
      await pick(dialog(page).getByRole("radio", { name: /^In part/ }));
      await dialog(page).getByRole("textbox", { name: "What it does", exact: true }).fill(does);
      await dialog(page).getByRole("textbox", { name: "What it does not", exact: true }).fill("The other.");
    };
    const isRefused = async () => {
      session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
      await dialog(page).getByRole("button", { name: "Say so" }).click();
      await page.getByRole("alert").getByText("What you said is there when you say it again.").waitFor();
      await page.getByRole("button", { name: "I have read this" }).click();
    };
    // Opened by its key it is said with the release that came out, and goes back to where the key opens.
    await byKey();
    assert.ok(await dialog(page).getByRole("radio", { name: "1.4", exact: true }).isChecked());
    await say("By its key.");
    await isRefused();
    await byKey();
    assert.deepEqual(await boxes(), ["By its key.", "The other."]);
    await dialog(page).getByRole("textbox", { name: "What it does", exact: true }).fill("");
    await dialog(page).getByRole("textbox", { name: "What it does not", exact: true }).fill("");
    await page.keyboard.press("Escape");
    // Opened from the question it goes back to the question, since whenever it was said to be so.
    const answer = row(page, 4).getByRole("button", { name: "No, say how it is" });
    await answer.click();
    await say("From the question.");
    // It grew by two boxes, and is whole on the page still.
    await until(() => dialog(page).evaluate((one) => one.getBoundingClientRect().bottom <= innerHeight), "all of it on the page");
    await pick(dialog(page).getByRole("radio", { name: "today" }));
    await isRefused();
    await answer.click();
    assert.deepEqual(await boxes(), ["From the question.", "The other."]);
    await page.keyboard.press("Escape");
    // Nobody is asked about a release that was dropped, and what was written is not lost with the question.
    Object.assign(first!, { dropped: true });
    theirs(session, { do: "comment-requirement", id: requirement(4), text: "1.4 is not to be." });
    await answer.waitFor({ state: "detached" });
    await byKey();
    assert.deepEqual(await boxes(), ["From the question.", "The other."]);
    await pick(dialog(page).getByRole("radio", { name: "today" }));
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await until(() => there(session, 4).mark?.does === "From the question.", "said");
    await until(() => page.evaluate(() => !/From the question/.test(JSON.stringify(localStorage))), "nothing of it left as not sent");
  });

  each("a refusal is of one project's page, and a refused requirement gives another none of its texts", async (session, page) => {
    const harbour = theirs(session, { do: "add-project", name: "Harbour two" }) as unknown;
    assert.ok(harbour);
    await session.open(AT);
    const refuse = () => (session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false });
    const told = page.getByRole("alert").getByText("Not like this.");
    refuse();
    await row(page, 3).focus();
    await page.keyboard.press("m");
    await page.keyboard.type("A word");
    await page.keyboard.press("ControlOrMeta+Enter");
    await told.waitFor();
    await page.getByRole("link", { name: /Harbour two/ }).first().click();
    await page.getByRole("heading", { level: 1, name: "Harbour two" }).waitFor();
    await told.waitFor({ state: "detached" });
    // Another one is being written by the time the first is refused, and has a text alone so far.
    await session.open(AT);
    refuse();
    const go = hold(session);
    await page.getByRole("button", { name: "Add a requirement" }).click();
    await page.keyboard.type("The first of two");
    await page.keyboard.press("ControlOrMeta+Enter");
    await dialog(page).waitFor({ state: "detached" });
    await page.getByRole("button", { name: "Add a requirement" }).click();
    await dialog(page).getByLabel("Text").fill("Of the second");
    go();
    await told.first().waitFor({ state: "attached" });
    assert.equal(await dialog(page).getByRole("textbox").first().inputValue(), "");
    assert.equal(await dialog(page).locator(".refused pre").innerText(), "The first of two");
    // Closed without a word more, what the first one said is still told of.
    await page.keyboard.press("Escape");
    assert.equal(await page.locator(".told pre").innerText(), "The first of two");
  });

  each("what was said of several for one release is confirmed in one answer, each as it was said", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    const since = { releases: ["00000000000000a1"] };
    one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-18" }];
    const said = { version: "7b1c22d9", is: "holds", since, at: "2026-12-13T09:00:00Z", by: "dana@example.com", by_id: "0123456789abcdef" } as const;
    one.requirements[3]!.coming = [said];
    one.requirements[6]!.coming = [{ ...said, is: "in_part", does: "The one.", does_not: "The other." }];
    one.requirements[7]!.coming = [said];
    await session.open(AT);
    const all = page.getByRole("note").filter({ hasText: "Yes, all" });
    assert.match(await all.innerText(), /1\.4 is out\. R4 and R8 were said to hold with 1\.4, and R7 to hold in part\. Is it so\?/);
    await all.getByRole("button", { name: "Look at each" }).click();
    await until(() => page.evaluate((id) => document.activeElement?.id === id, requirement(4)), "the focus is on the first of them");
    assert.equal(await page.locator("[data-requirement]").count(), 4);
    await row(page, 7).getByText("1.4 is out. Is it so that it does “The one.” and does not “The other.”?").waitFor();
    // With another filter on, the first of them may not be shown.
    await page.getByRole("button", { name: /^\d+ holds?$/ }).click();
    await all.getByRole("button", { name: "Look at each" }).click();
    await until(() => page.evaluate((id) => document.activeElement?.id === id, requirement(4)), "the first of them again");
    // One that is refused says which it was, and nobody typed what it said.
    session.server.switches.refuse = { code: "forbidden", message: "Not that one.", retryable: false };
    await all.getByRole("button", { name: "Yes, all 3 are so" }).click();
    assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).id), requirement(4), "the focus is on the first of them");
    const refused = page.getByRole("alert").filter({ hasText: "Not that one." });
    assert.match(await refused.innerText(), /R4/);
    assert.equal(await page.getByText("All 3 are confirmed").count(), 0, "nothing says that all are, when one was refused");
    await row(page, 4).getByRole("button", { name: "Yes, it holds" }).click();
    await until(() => !there(session, 4).coming, "said again");
    await all.waitFor({ state: "detached" });
    await until(() => [4, 7, 8].every((nth) => there(session, nth).mark?.since && !there(session, nth).coming), "all three");
    assert.equal(await row(page, 4).getByText("not confirmed").count(), 0);
    const { is, does, does_not } = there(session, 7).mark!;
    assert.deepEqual([is, does, does_not, there(session, 8).mark!.is, there(session, 8).mark!.since], ["in_part", "The one.", "The other.", "holds", since]);
  });

  each("what is begun about one release is there again for that release alone", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-11" }, { id: "00000000000000a2", name: "1.5", published: "2026-12-18" }];
    const said = { is: "holds", at: "2026-12-10T09:00:00Z", by: "dana@example.com" } as const;
    one.requirements[3]!.coming = [{ ...said, version: "7b1c22d9", since: { releases: ["00000000000000a1"] } }, { ...said, version: "7b1c22d8", since: { releases: ["00000000000000a2"] } }];
    await session.open(AT);
    const ask = async (name: string) => {
      await row(page, 4).getByRole("note").filter({ hasText: `${name} is out` }).getByRole("button", { name: "No, say how it is" }).click();
      await dialog(page).waitFor();
    };
    const does = dialog(page).getByRole("textbox", { name: "What it does", exact: true });
    const chosen = () => dialog(page).getByRole("radio").evaluateAll((all) => all.filter((one) => (one as HTMLInputElement).checked).map((one) => one.closest("label")!.innerText.trim()));
    await ask("1.5");
    await dialog(page).getByText("some of it is true").click();
    await does.fill("Of one five.");
    await page.keyboard.press("Escape");
    await row(page, 4).focus();
    await page.keyboard.press("s");
    await dialog(page).waitFor();
    assert.ok(!(await chosen()).some((name) => /In part/.test(name)), "nothing of the other in it");
    await page.keyboard.press("Escape");
    await ask("1.4");
    assert.ok((await chosen()).includes("1.4") && (await does.count()) === 0);
    await page.keyboard.press("Escape");
    await ask("1.5");
    assert.deepEqual([(await chosen()).includes("1.5"), await does.inputValue()], [true, "Of one five."]);
  });

  each("what was said today is not taken for an answer about a release, and one that was dropped is named", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-11" }, { id: "00000000000000a2", name: "1.5", dropped: true }];
    const said = { version: "7b1c22d9", is: "in_part", does: "The one.", does_not: "The other.", at: "2026-12-10T09:00:00Z", by: "dana@example.com" } as const;
    one.requirements[0]!.coming = [{ ...said, since: { releases: ["00000000000000a1"] } }];
    one.requirements[7]!.coming = [{ ...said, since: { releases: ["00000000000000a1", "00000000000000a2"] } }];
    one.requirements[1]!.doubt = { since: "2026-12-20T10:00:00Z", after: [{ cause: "release_dropped", release: "00000000000000a2", at: "2026-12-20T10:00:00Z", by: "sam@example.com" }] };
    await session.open(AT);
    assert.match(await row(page, 8).innerText(), /In part with 1\.4 and 1\.5 \(dropped\): said for a release, not confirmed\./);
    assert.equal(await row(page, 8).getByRole("note").count(), 0);
    await row(page, 2).getByText("after 1.5 was dropped").waitFor();
    // By its key it is about today, as before; the release is there to be chosen.
    await row(page, 1).focus();
    await page.keyboard.press("s");
    const checked = (name: string) => dialog(page).getByRole("radio", { name, exact: true }).isChecked();
    assert.deepEqual([await checked("today"), await checked("1.4")], [true, false]);
    await dialog(page).getByText("none of it is true").click();
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await until(() => there(session, 1).reads === "no_longer", "said of today");
    // That leaves the question, and an answer to it leaves what was said of today.
    await row(page, 1).getByRole("button", { name: "Yes, it is so" }).click();
    await row(page, 1).getByRole("note").waitFor({ state: "detached" });
    await until(() => !there(session, 1).coming, "confirmed");
    assert.match(await row(page, 1).innerText(), /^No longer/);
    assert.equal(there(session, 1).reads, "no_longer");
  });

  each("what changed says how many older ones it does not show", async (session, page) => {
    await page.route("**/project-since", async (route) => {
      const response = await route.fetch();
      const answer = (await response.json()) as { result: object };
      await route.fulfill({ response, json: { ...answer, result: { ...answer.result, more: 3, finished: [] } } });
    });
    // The page tells the last days, and what the made-up project has of its own grows older than that.
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "does_not_hold" });
    await session.open(AT);
    const part = page.getByRole("region", { name: "What changed", exact: true });
    await part.locator(".lines li").first().waitFor();
    // While some of those that came are folded away too, the button speaks of them.
    const all = part.getByRole("button", { name: /^Show all/ });
    if (await all.count()) await all.click();
    await part.getByText("And 3 older ones, which are not shown.").waitFor();
  });

  each("a release that was taken back in another tool is one line on Home, with the work that came back with it", async (session, page) => {
    const { held, projects } = session.board();
    const at = new Date().toISOString();
    const [work, moved] = [...held.values()].map(({ whole }) => whole).filter(({ kind, list, state, shipped }) => !kind && list === "done" && !hasEnded({ state }) && !shipped) as [ItemWhole, ItemWhole];
    for (const [one, what] of [[work, "reopened"], [moved, "retitled; reopened"]] as const) {
      one.updated_at = at;
      one.history.push({ at, by: "", what, theirs: { tool: "jira" } });
    }
    const one = (projects as unknown as { all: Map<string, { project: Project }> }).all.get(LANTERN)!;
    one.project.releases.push({ id: "00000000000000f4", name: "4.0 Quay", had_carried: [work.id, moved.id] });
    projects.back.set("00000000000000f4", { at, by: "", theirs: { tool: "jira" } });
    await session.open("home");
    const part = page.getByRole("region", { name: "What changed", exact: true });
    const line = part.getByRole("link", { name: /4\.0 Quay is not out any more/ });
    await line.getByText(/^Taken back in Jira · 2 work items are back in \S+$/).waitFor();
    // What was changed in another way too, in the same moment, keeps its line.
    await part.locator(`[data-id="${moved.id}"]`).waitFor();
    assert.equal(await part.locator(`[data-id="${work.id}"]`).count(), 0);
    await line.click();
    await panel(page).getByRole("heading", { name: "4.0 Quay" }).waitFor();
    // What becomes of the work later is a line of its own again.
    theirs(session, { do: "comment", id: work.id, text: "It needs another look." });
    await session.open("home");
    await part.locator(`[data-id="${work.id}"]`).waitFor();
    await line.waitFor();
  });

  each("a release that came out in another tool is one line on Home, with the work that it alone changed", async (session, page) => {
    const { held, projects } = session.board();
    const at = new Date().toISOString();
    const open = [...held.values()].map(({ whole }) => whole).filter(({ kind, state }) => !kind && !hasEnded({ state }));
    const [work, left, moved] = open as [ItemWhole, ItemWhole, ItemWhole];
    for (const [one, what] of [[work, "ended: done; its version is out in Jira"], [left, "said that it is for no release now"], [moved, "retitled; ended: done; its version is out in Jira"]] as const) {
      one.updated_at = at;
      one.history.push({ at, by: "", what, theirs: { tool: "jira" } });
    }
    const one = (projects as unknown as { all: Map<string, { project: Project }> }).all.get(LANTERN)!;
    one.project.releases.push({ id: "00000000000000f5", name: "4.1 Quay", published: at.slice(0, 10) });
    projects.out.set("00000000000000f5", { at, by: "", theirs: { tool: "jira" }, went: 2, left: 1, with_it: [work.id, left.id] });
    await session.open("home");
    const part = page.getByRole("region", { name: "What changed", exact: true });
    const line = part.getByRole("link", { name: /4\.1 Quay came out/ });
    await line.getByText("Out in Jira · 2 work items went out with it, and 1 did not", { exact: true }).waitFor();
    // What was changed in another way too keeps its line, which says why it ended.
    await part.locator(`[data-id="${moved.id}"]`).getByText("In Jira: retitled; its version is out; done here").waitFor();
    assert.deepEqual([await part.locator(`[data-id="${work.id}"]`).count(), await part.locator(`[data-id="${left.id}"]`).count()], [0, 0]);
    await line.click();
    await panel(page).getByRole("heading", { name: "4.1 Quay" }).waitFor();
  });

  each("a release that somebody took back here stands on Home under their name, and as new to everybody else", async (session, page) => {
    await session.open("home");
    const part = page.getByRole("region", { name: "What changed", exact: true });
    await part.locator(".lines li").first().waitFor();
    await looked(page);
    // Another page, and back to Home: what happens between the two is new there.
    await session.open("board");
    const { projects, people } = session.board();
    const at = new Date().toISOString();
    const one = (projects as unknown as { all: Map<string, { project: Project }> }).all.get(LANTERN)!;
    for (const [id, name, who] of [["00000000000000f6", "4.2 Quay", people[1]!], ["00000000000000f7", "4.3 Quay", people[0]!]] as const) {
      one.project.releases.push({ id, name });
      projects.back.set(id, { at, by: who.name, by_id: who.id });
    }
    const kept = await page.evaluate(() => JSON.stringify(Object.entries(localStorage).filter(([key]) => key.startsWith("brigade-looked "))));
    await session.open("home");
    const other = part.getByRole("link", { name: /4\.2 Quay is not out any more/ });
    await other.getByText(/^dana$/).waitFor();
    assert.equal(await other.evaluate((a) => a.classList.contains("fresh")), true, `new since the last look, which was kept as ${kept}, and it was taken back at ${at}`);
    const yours = part.getByRole("link", { name: /4\.3 Quay is not out any more/ });
    await yours.waitFor();
    assert.equal(await yours.evaluate((a) => a.classList.contains("fresh")), false);
  });

  inEachZone(each, "what changed since a day is on the project's page, and the day is in its address", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    for (const need of one.requirements) delete need.doubt;
    await session.open(AT);
    const part = page.getByRole("region", { name: "What changed", exact: true });
    await part.getByText(/^Nothing to tell of the project, its requirements, its releases and its work since /).waitFor();
    assert.equal(await page.getByRole("link", { name: /change/ }).count(), 0);
    // Somebody else's word comes in by itself, and so does the end of a roadmap item.
    theirs(session, { do: "mark-requirement", id: requirement(4), is: "does_not_hold" });
    await part.getByRole("link", { name: /R4 was said not to hold/ }).waitFor();
    // What somebody writes on the project is told with who wrote it, and leads to all of it.
    theirs(session, { do: "comment-project", id: LANTERN, text: "**Ruled** by Ada: no more than two boats.\n\nThe rest is as it was." });
    const comment = part.getByRole("link", { name: /“Ruled by Ada: no more than two boats\. The rest is as it was\.”.*commented on the project/s });
    await comment.click();
    await until(() => page.evaluate(() => document.activeElement?.id === "comments"), "the focus on the comments");
    theirs(session, { do: "edit-project", id: LANTERN, out_of_scope: { was: project(session).out_of_scope?.text ?? "", is: "Boats on land." } });
    await part.getByRole("link", { name: /^What it is not to do was changed/ }).waitFor();
    // Before the server has said what changed, what the page has itself is not told as if it were all.
    session.server.switches.failing.set("project-since", { code: "unavailable", message: "Not now.", retryable: true });
    await session.open(AT);
    await part.getByText("Reading what changed").waitFor();
    assert.deepEqual([await part.locator("li").count(), await page.getByRole("link", { name: /change/ }).count()], [0, 0]);
    session.server.switches.failing.delete("project-since");
    await session.open(AT);
    await part.getByRole("link", { name: /R4 was said not to hold/ }).waitFor();
    // The first lines say how much it is, and a press goes to it.
    await page.locator("header").getByRole("link", { name: "3 changes in the last 7 days" }).click();
    await until(() => page.evaluate(() => document.activeElement?.id === "what-changed"), "the focus on what changed");
    const goal = there(session, 2).served_by![0]!;
    theirs(session, { do: "state", id: goal.id, is: "later" });
    await part.getByRole("link", { name: new RegExp(`${goal.number} was put off`) }).click();
    await panel(page).waitFor();
    // Its first link on the page is under a requirement, and the focus goes back to this one.
    await page.keyboard.press("Escape");
    await until(() => page.evaluate((id) => !!document.activeElement?.matches(`#what-changed a[data-id="${id}"]`), goal.id), "the focus on what was pressed there");
    // What holds and may no longer be so is news as well, until somebody says that it is still so.
    await session.open(AT);
    const held = project(session).requirements.find(({ reads, doubt, served_by }) => reads === "holds" && !doubt && served_by?.some(({ stands }) => stands === "lists"))!;
    const work = held.served_by!.find(({ stands }) => stands === "lists")!;
    theirs(session, { do: "state", id: work.id, is: "later" });
    const doubt = part.getByRole("link", { name: new RegExp(`${held.label} is in doubt.*after ${work.number} “`, "s") });
    await doubt.click();
    await until(() => page.evaluate((id) => document.activeElement?.closest("[data-requirement]")?.id === id, held.id), "the focus on the requirement, which asks");
    theirs(session, { do: "same-requirement", id: held.id });
    await part.getByRole("link", { name: `${held.label} was said to be still so` }).waitFor();
    assert.equal(await doubt.count(), 0);
    // One that the filter leaves out is shown again, and has the focus.
    await page.getByRole("button", { name: /hold$/ }).first().click();
    await row(page, 4).waitFor({ state: "detached" });
    await part.getByRole("link", { name: /R4 was said not to hold/ }).click();
    await row(page, 4).waitFor();
    await until(() => page.evaluate((id) => document.activeElement?.id === id, requirement(4)), "the focus on it");
    // From the day a release came out on.
    one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-11-20" }];
    await session.open(AT);
    await part.getByRole("button", { name: "The last 7 days" }).click();
    await dialog(page).getByRole("option", { name: /Since 1\.4 came out/ }).click();
    await until(() => new URL(page.url()).searchParams.get("since") === "2026-11-20", "the day in the address");
    await part.getByRole("button", { name: /^Show all/ }).click();
    assert.equal(await page.evaluate(() => document.activeElement?.tagName === "A" && [...document.querySelectorAll("#what-changed .lines li")].indexOf(document.activeElement.closest("li")!)), 6, "the focus is on the first that it showed");
    await part.getByText("1.4 came out").waitFor();
    // Another day, written.
    await part.getByRole("button", { name: `Since ${dayWords("2026-11-20")}` }).click();
    await page.keyboard.type("2026-12-01");
    await dialog(page).getByRole("option", { name: `Since ${dayWords("2026-12-01")}` }).waitFor();
    await page.keyboard.press("Enter");
    await until(() => new URL(page.url()).searchParams.get("since") === "2026-12-01", "that day in the address");
    // Also one that the list has under other words, which the day does not find.
    const monthAgo = await page.evaluate(() => {
      const now = new Date();
      return new Date(now.getFullYear(), now.getMonth(), now.getDate() - 30).toLocaleDateString("sv");
    });
    await part.getByRole("button", { name: `Since ${dayWords("2026-12-01")}` }).click();
    await page.keyboard.type(monthAgo);
    await dialog(page).getByRole("option", { name: /^Since / }).waitFor();
    await page.keyboard.press("Enter");
    await until(() => new URL(page.url()).searchParams.get("since") === monthAgo, "the day of a month ago in the address");
    // One that came out yesterday is found by its name, beside the day that everybody has, and two of one day are one choice.
    const day = (back: number) => new Date(Date.now() - back * 86_400_000).toLocaleDateString("sv");
    one.project.releases.push({ id: "00000000000000a2", name: "1.5", published: day(1) }, { id: "00000000000000a3", name: "1.6", published: day(12) }, { id: "00000000000000a4", name: "1.7", published: day(12) });
    theirs(session, { do: "comment-project", id: LANTERN, text: "Out." });
    await session.open(AT);
    await part.getByRole("button", { name: "The last 7 days" }).click();
    await dialog(page).getByRole("option", { name: /Since 1\.[67] and 1\.[67] came out/ }).waitFor();
    await page.keyboard.type("1.5");
    await dialog(page).getByRole("option", { name: /Since yesterday.*1\.5 came out/s }).waitFor();
    await page.keyboard.press("Enter");
    await until(() => new URL(page.url()).searchParams.get("since") === day(1), "yesterday in the address");
    await session.open(`${AT}?since=2026-12-01`);
    assert.equal(await part.getByText("1.4 came out").count(), 0);
  });

  each("a roadmap item is taken off a requirement, and j goes among those of the one project", async (session, page) => {
    await session.open(AT);
    const goal = there(session, 4).served_by![0]!;
    await row(page, 4).focus();
    await page.keyboard.press("p");
    await dialog(page).getByRole("option", { name: new RegExp(`${goal.number} .*take it off`) }).click();
    await until(() => !there(session, 4).served_by?.some(({ id }) => id === goal.id), "it no longer serves it");
    await session.open(`roadmap?project=${LANTERN}`);
    const goals = page.locator(".goal [data-id]");
    await goals.first().focus();
    for (let nth = 0; nth < 8; nth++) await page.keyboard.press("j");
    const at = await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id);
    assert.equal(session.there(at!).in_project, LANTERN);
    // Somebody else puts it into no project: it leaves this roadmap, which says so and gives the focus to no other.
    const gone = await goals.first().getAttribute("data-id");
    await goals.first().focus();
    theirs(session, { do: "in-project", id: gone!, project: null });
    await page.getByRole("status").getByText(`${session.there(gone!).number} ${session.there(gone!).title} is in no project now.`).waitFor();
    assert.equal(await page.evaluate(() => document.activeElement === document.body), true);
    await goals.first().focus();
    await page.keyboard.press("Enter");
    await panel(page).waitFor();
    for (let nth = 0; nth < 8; nth++) {
      const id = new URL(page.url()).pathname.split("/").at(-1)!;
      assert.equal(session.there(id).in_project, LANTERN);
      await page.keyboard.press("j");
    }
  });

  each("a work item says how many it serves until their project is read, and none once the last is taken off", async (session, page) => {
    session.server.switches.failing.set("project", { code: "unavailable", message: "Not now.", retryable: true });
    const goal = [...session.board().held.values()].map(({ whole }) => whole).find(({ serves, kind }) => kind && serves?.length === 2)!;
    await session.open(`roadmap/${goal.id}`);
    await panel(page).getByRole("button", { name: "Serves: 2 requirements" }).waitFor();
    session.server.switches.failing.delete("project");
    await panel(page).getByRole("button", { name: /^Serves: R\d/ }).waitFor();
    const answer = hold(session);
    await panel(page).focus();
    await page.keyboard.press("Shift+P");
    for (const id of goal.serves!) {
      const { label } = project(session).requirements.find((one) => one.id === id)!;
      await dialog(page).getByRole("option", { name: new RegExp(`${label} `) }).click();
    }
    await dialog(page).getByRole("button", { name: "Done" }).click();
    await panel(page).getByRole("button", { name: "Serves: No requirement" }).waitFor();
    answer();
  });

  withEachLetters(each, "long names stay on a phone's page", async (session, page) => {
    for (const name of ["A name of a project with as many words as it has", "Donaudampfschifffahrtsgesellschaftskapitaensmuet"]) {
      theirs(session, { do: "rename-project", id: LANTERN, name });
      await page.setViewportSize({ width: 390, height: 800 });
      for (const at of [AT, "roadmap"]) {
        await session.open(at);
        await page.locator("#main").getByText(name).first().waitFor();
        const out = await page.evaluate(() => [...document.querySelectorAll("#main *")].filter((one) => {
          const { left, right, width } = one.getBoundingClientRect();
          return width > 1 && (right > innerWidth + 1 || left < -1) && !one.closest(".either input");
        }).map((one) => `${one.tagName}.${one.className} ${one.textContent!.slice(0, 40)}`));
        assert.deepEqual(out, [], `${at} with ${name}`);
        if (at === AT) {
          const [crumb, add] = await Promise.all([page.locator(".crumbs").boundingBox(), page.locator(".top .first").boundingBox()]);
          assert.ok(crumb!.x + crumb!.width <= add!.x + 1, "the name ends before the button");
        }
      }
    }
  });

  withEachLetters(each, "the requirement that one goes to is under the line with the counts, and not behind it", async (session, page) => {
    /** How much of the one with the focus is under the line, in pixels. */
    const covered = () => page.evaluate(() => {
      const line = document.querySelector(".tally")!.getBoundingClientRect();
      return Math.round(line.bottom - document.activeElement!.closest("[data-requirement]")!.getBoundingClientRect().top);
    });
    const { requirements } = session.board().projects.page(LANTERN);
    for (const [width, height] of [[1440, 500], [390, 600]] as const) {
      await page.setViewportSize({ width, height });
      await session.open(AT);
      await row(page, 1).waitFor();
      // Past the end is the end.
      for (const _ of requirements) await page.keyboard.press("j");
      for (let nth = 1; nth < requirements.length; nth++) {
        await page.keyboard.press("k");
        assert.ok((await covered()) <= 1, `k, ${nth} up, ${width} wide: ${await covered()}`);
      }
      // A press on what changed goes there too.
      theirs(session, { do: "mark-requirement", id: requirements.at(-3)!.id, is: width > 400 ? "does_not_hold" : "holds" });
      await page.getByRole("region", { name: "What changed", exact: true }).getByRole("link", { name: new RegExp(`${requirements.at(-3)!.label} was said`) }).first().click();
      await until(() => page.evaluate((id) => document.activeElement?.closest("[data-requirement]")?.id === id, requirements.at(-3)!.id), "it there");
      assert.ok((await covered()) <= 1, `a link, ${width} wide: ${await covered()}`);
    }
  });

  each("signing out leaves no question and no text behind", async (session, page) => {
    const goal = [...session.board().held.values()].map(({ whole }) => whole).find(({ serves }) => serves?.includes(requirement(4)))!;
    await session.open(`roadmap/${goal.id}`);
    await panel(page).getByRole("button", { name: "Close it" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await page.locator(".to-say").first().waitFor();
    await page.getByRole("button", { name: /^Your account/ }).click();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.locator(".to-say").first().waitFor({ state: "detached" });
  });
}
