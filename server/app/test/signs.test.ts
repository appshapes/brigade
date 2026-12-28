// The sign before a work item (work item 709): that of its list while it is work, and of how it ended once it is none, whatever list
// it ended in. The flag is a roadmap item's alone.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import { withProjects } from "../standin/made.ts";
import type { Whole } from "../standin/board.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, KINDS, panel, saysToo, Session, until } from "./browser.ts";

/** What each sign has that no other has, and the token its colour is. */
const SIGNS = {
  done: [".mark.finished .tick-of", "--good"],
  dropped: ['path[d="m4 4 8 8M12 4l-8 8"]', "--quiet"],
  later: ['path[d^="M4.25 2.75h7.5"]', "--quiet"],
  ended: ['.mark path[d="M5.25 8h5.5"]', "--edge"],
  goal: ['path[d="M3.75 14V2.5"]', undefined],
} as const;
type Way = Exclude<keyof typeof SIGNS, "goal">;
const WAYS: Way[] = ["done", "dropped", "later", "ended"];
const WORDS: Record<Way, string> = { done: "Done", dropped: "Dropped", later: "Put off", ended: "Ended" };

/** Which signs stand in a line: one, and `list` for one of a list that is not for finished work. "What changed" has none that is quiet but the dash. */
const signIn = async (line: Locator, isQuiet = true): Promise<string> => {
  await line.waitFor();
  return line.evaluate((line, [signs, isQuiet]) => {
    const drawn = [...line.querySelectorAll("svg")].filter((svg) => !svg.closest(".urgent, .face"));
    return drawn.map((svg) => {
      const found = Object.entries(signs).find(([, [what]]) => [...line.querySelectorAll(what)].some((one) => svg.contains(one)));
      if (!found) return svg.matches(".mark") ? "list" : "another";
      const [name, [, token]] = found;
      if (token) {
        const probe = Object.assign(document.createElement("i"), { style: `color: var(${token === "--quiet" && !isQuiet ? "--text" : token})` });
        line.append(probe);
        const isIts = getComputedStyle(svg).color === getComputedStyle(probe).color;
        probe.remove();
        if (!isIts) return `${name} in another colour`;
      }
      return name;
    }).join();
  }, [SIGNS, isQuiet] as unknown as [Record<string, [string, string | undefined]>, boolean]);
};
const lineOf = (at: Page | Locator, id: string): Locator => at.locator(`a[data-id="${id}"]`).first();

/** Says how an item stands before a page asks. Nobody can say "ended" now: an older Brigade wrote it. */
function stands(session: Session, item: Whole, how: Way): void {
  elsewhere(session.board(), { do: "state", id: item.id, is: how === "ended" ? "dropped" : how });
  if (how === "ended") session.there(item.id).state = "ended";
}
const all = (session: Session): Whole[] => [...session.board().held.values()].map(({ whole }) => whole);
const open = (session: Session, fits: (item: Whole) => boolean = () => true): Whole[] => all(session).filter((item) => !item.kind && item.state === "open" && item.stands === "lists" && fits(item));

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, isDark = false) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context: { colorScheme: isDark ? "dark" : "light" } });
      try {
        // How each stands is made out when the board is read, and a test comes before the page does that.
        withProjects(session.board());
        session.board().board("", "");
        await run(session, session.page);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  for (const isDark of [false, true]) {
    each(`the search has the sign of how each ended, whatever list it ended in${isDark ? ", dark" : ""}`, async (session, page) => {
      const { lists: named } = session.board().board("", "");
      const lists = named.map(({ key }) => key);
      const isHidden = (list: string) => !!named.find(({ key }) => key === list)?.hidden;
      const finished = session.board().board("", "").finished_list!;
      const made: [id: string, sign: string, word: string][] = [];
      for (const list of lists) {
        const [still, ...rest] = open(session, ({ title }) => !title.startsWith("Signpost"));
        still!.title = `Signpost of${list} open`;
        elsewhere(session.board(), { do: "move", id: still!.id, list });
        // What stands in a hidden list is put off by that.
        made.push([still!.id, list === finished ? "done" : isHidden(list) ? "later" : "list", isHidden(list) ? WORDS.later : ""]);
        for (const [nth, how] of WAYS.entries()) {
          const one = rest[nth]!;
          one.title = `Signpost of${list} ${how}`;
          elsewhere(session.board(), { do: "move", id: one.id, list });
          stands(session, one, how);
          // What ended in the list for finished work was done, whether anybody said so or not.
          const is = how === "ended" && list === finished ? "done" : how;
          made.push([one.id, is, WORDS[is]]);
        }
      }
      for (const [nth, [id, sign, word]] of made.entries()) {
        // Those of one list at a time: a search shows so many and no more.
        if (nth % 5 === 0) await session.open(`search?words=signpost+of${lists[nth / 5]}`);
        const line = lineOf(page.locator("main"), id);
        assert.equal(await signIn(line), sign, session.there(id).title);
        if (word) assert.equal((await line.locator(".in").innerText()).trim(), word);
      }
    }, isDark);
  }

  each("so have a requirement, a roadmap item, the roadmap and a star, and the fact \"List\" keeps its list's sign", async (session, page) => {
    const goal = all(session).find(({ id, kind, project, stands }) => kind && project && stands === "lists" && open(session, ({ roadmap, list }) => roadmap === id && list !== "done").length >= 4)!;
    const under = open(session, ({ roadmap }) => roadmap === goal.id).slice(0, 4);
    const { requirements } = session.board().projects.page(goal.project!);
    const one = requirements[0]!;
    for (const [nth, how] of WAYS.entries()) {
      elsewhere(session.board(), { do: "serves", id: under[nth]!.id, add: [one.id], remove: [] });
      stands(session, under[nth]!, how);
    }
    const those = async (at: Locator, where: string) => {
      for (const [nth, how] of WAYS.entries()) assert.equal(await signIn(lineOf(at, under[nth]!.id)), how, `${where}: ${how}`);
    };
    await session.open(`projects/${goal.project}`);
    await those(page.locator(`[id="${one.id}"]`), "a requirement");
    await session.open(`board/${goal.id}`);
    await those(panel(page), "a roadmap item");
    await session.open(`board/${under[1]!.id}`);
    assert.equal(await panel(page).locator('[data-fact="List"] svg').first().evaluate((svg) => svg.matches(".mark:not(.over)")), true, "the list has its own");
    await page.keyboard.press("Escape");
    // Each is starred on its own page, and the roadmap item too.
    for (const { id } of [...under, goal]) {
      await session.open(`board/${id}`);
      await page.getByRole("button", { name: /^Star / }).first().click();
    }
    const stars = page.locator(".stars li a");
    await until(async () => (await stars.count()) === 5, "five stars");
    assert.deepEqual(await Promise.all([0, 1, 2, 3, 4].map((nth) => signIn(stars.nth(nth)))), ["goal", ...WAYS.toReversed()], "the last one first");
    // One keeps its colour while it is open.
    await session.open(`board/${under[1]!.id}`);
    assert.equal(await signIn(page.locator(".stars li a[aria-current]")), "dropped");
    // The roadmap shows no work that is over, and what is put off at a press.
    await session.open("roadmap");
    const row = page.locator("li", { has: page.locator(`[data-row="${goal.id}"]`) });
    await row.locator("[data-row] button[aria-expanded]").click();
    assert.equal(await signIn(lineOf(row, under[2]!.id)), "later");
  });

  each("\"What changed\" has the same signs, and the flag for no work item", async (session, page) => {
    const goal = all(session).find(({ id, kind, project, stands }) => kind && project && stands === "lists" && open(session, ({ roadmap }) => roadmap === id).length >= 4)!;
    const under = open(session, ({ roadmap }) => roadmap === goal.id).slice(0, 4);
    for (const [nth, how] of WAYS.entries()) stands(session, under[nth]!, how);
    await session.open(`projects/${goal.project}`);
    const part = page.getByRole("region", { name: "What changed", exact: true });
    for (const [nth, how] of WAYS.entries()) assert.equal(await signIn(lineOf(part, under[nth]!.id), false), how, how);
  });
}
