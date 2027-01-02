// What came from another tool, such as Trello (work item 757): a work item says where it is from and what its card says, whoever wrote
// there is named with it, and somebody who is known from there alone can be given work and is asked nothing.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import type { ItemWhole } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, panel, saysToo, Session, until } from "./browser.ts";
import { inEachZone } from "./when.ts";

const MIRA = "00000000000000d1";
const JONAS = "00000000000000d2";
const KIM = "00000000000000c1";
const [there, by] = [(id: string) => `5f0000000000000000000${id}`, (name: string) => `${name}, on Trello`];

/** Two who came with Trello and are not here yet, and one work item that did. */
function came(session: Session, id: string, team: string): ItemWhole {
  const board = session.board(team);
  board.people.push(
    { id: MIRA, name: "Mira Lund", elsewhere: [{ tool: "trello", id: there("a01"), name: "miralund" }], not_here: true },
    { id: JONAS, name: "Jonas Beck", elsewhere: [{ tool: "trello", id: there("a02"), name: "jonas-b" }], not_here: true },
  );
  board.people.find(({ id }) => id === KIM)!.elsewhere = [{ tool: "trello", id: there("a03"), name: "kim-ortiz" }];
  const { whole } = board.held.get(id)!;
  Object.assign(whole, {
    assignee: "Mira Lund", assignee_id: MIRA, tags: ["Bug"], description: "The crew waves them through.",
    created_by: by("Mira Lund"), created_theirs: { tool: "trello", by: there("a01") },
    elsewhere: {
      tool: "trello", id: there("b01"), number: whole.number, link: "https://trello.com/c/AbCd1234", board: "Ferry app", list: "Doing it", stands: "open",
      people: [{ id: there("a01"), name: "Mira Lund", person_id: MIRA }, { id: there("a03"), name: "Kim Ortiz", person_id: KIM }], files: 2, comments_left: 1,
      added: { ticks: [{ name: "What to try it on", items: [{ text: "An old Android", done: true }, { text: "The crew's own scanner" }] }], due: "2027-01-05T12:00:00Z" },
    },
    comments: [
      { at: "2026-12-20T09:00:00Z", by: by("Mira Lund"), text: "They were off by four.", theirs: { tool: "trello", id: there("c01"), by: there("a01") }, changed_at: "2026-12-21T09:00:00Z" },
      { at: "2026-12-22T09:00:00Z", by: by("Kim Ortiz"), text: "", theirs: { tool: "trello", id: there("c02"), by: there("a03"), deleted: true }, changed_at: "2026-12-23T09:00:00Z" },
      { at: "2026-12-24T09:00:00Z", by: "Kim Ortiz, on Trello", text: "A name that only looks like it." },
    ],
    history: [{ at: "2026-12-19T09:00:00Z", by: by("Mira Lund"), what: "created in Todo", theirs: { tool: "trello", by: there("a01") } }],
  } satisfies Partial<ItemWhole>);
  return whole;
}

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page, id: string) => Promise<void>, { team = TEAMS.ours, before = () => {} }: { team?: string; before?: (whole: ItemWhole, session: Session) => void } = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      try {
        for (const { whole } of session.board(team).held.values()) whole.comments = [];
        const { id } = session.some(({ stands, list, waits_on, kind }) => stands === "lists" && list === "todo" && !waits_on && !kind, team);
        before(came(session, id, team), session);
        await session.open(`board/${id}`, team);
        await panel(session.page).getByText("Comments and history").waitFor();
        await run(session, session.page, id);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });
  const fact = async (page: Page, name: string): Promise<string> => (await panel(page).locator(`[data-fact="${name}"] dd`).innerText()).replace(/\s+/g, " ").trim();
  const press = async (page: Page, key: string) => {
    await panel(page).focus();
    await page.keyboard.press(key);
  };

  each("whoever is on the card beside has the name that they have here today, and somebody the team does not know the card's", async (_, page) => {
    assert.match(await fact(page, "And on it"), /Kim Ortiz \(kim-ortiz\) ?, \S*\s?Rosa Vint$/);
  }, {
    before: (whole, session) => {
      session.board().people.find(({ id }) => id === KIM)!.name = "Kim Ortiz (kim-ortiz)";
      whole.elsewhere!.people!.push({ id: there("a09"), name: "Rosa Vint" });
    },
  });

  inEachZone(each, "a work item says which card it is from, who else is on that, and what it says beside the description", async (session, page, id) => {
    assert.match(await fact(page, "Assigned to"), /Mira Lund, on Trello$/);
    assert.match(await fact(page, "And on it"), /^And on it: \S*\s?Kim Ortiz$/, "and not whoever it is assigned to again");
    assert.match(await fact(page, "Trello"), /Ferry app, in Doing it there, with 2 files$/);
    const card = panel(page).getByRole("link", { name: /^Ferry app/ });
    assert.equal(await card.getAttribute("href"), "https://trello.com/c/AbCd1234");
    assert.equal(await card.getAttribute("rel"), "noopener noreferrer");
    const added = panel(page).getByRole("region", { name: "What the card on Trello says too" });
    const ticks = added.getByRole("list", { name: "What to try it on" }).getByRole("listitem");
    assert.equal(await ticks.count(), 2);
    assert.equal(await ticks.nth(0).getByRole("img").getAttribute("aria-label"), "Done:");
    assert.equal(await ticks.nth(1).getByRole("img").getAttribute("aria-label"), "Not done:");
    await added.getByText("Due on Trello: January 5").waitFor();
    await added.getByText("You can change these on Trello.").waitFor();
    // What a person writes anew here is the description alone.
    await panel(page).getByRole("region", { name: "Description" }).getByRole("button", { name: /^Edit/ }).click();
    assert.equal(await panel(page).getByRole("textbox", { name: /description/i }).inputValue(), "The crew waves them through.");
    await panel(page).getByText("1 comment stayed on Trello.", { exact: true }).waitFor();
    assert.ok(session.there(id));
  });

  const to = (item: ItemWhole, links: number) => {
    const page = (nth: number) => ({ link: `https://harbour.example/timetable/${nth}` });
    item.elsewhere!.links = [{ name: "The café's menu", link: "https://harbour.example/men%C3%BC%27s" }, { link: "https://trello.com/c/EfGh5678" }, ...Array.from({ length: links - 2 }, (_, at) => page(at + 3))];
  };

  each("the links on the card stand among its facts, and one to a card that is here opens the work item", async (session, page) => {
    const links = panel(page).locator('[data-fact="Links to"]').getByRole("link");
    const other = session.some(({ stands, list, kind }) => stands === "lists" && list === "doing" && !kind);
    await until(async () => (await links.count()) === 5, "five of them, and how many more there are");
    assert.deepEqual([await links.nth(0).innerText(), await links.nth(0).getAttribute("href"), await links.nth(0).getAttribute("rel")], ["The café's menu", "https://harbour.example/men%C3%BC%27s", "noopener noreferrer"]);
    assert.equal(await links.nth(2).innerText(), "harbour.example/timetable/3");
    await panel(page).getByRole("button", { name: "4 more links" }).click();
    await until(async () => (await links.count()) === 9, "all of them");
    await until(() => links.nth(5).evaluate((one) => one === document.activeElement), "the first that came has the focus");
    assert.equal(await links.nth(1).innerText(), `${other.number} ${other.title}`);
    await links.nth(1).click();
    await panel(page).getByRole("heading", { level: 1, name: other.title }).waitFor();
  }, { before: (whole, session) => {
    to(whole, 9);
    const { id, number } = session.some(({ stands, list, kind }) => stands === "lists" && list === "doing" && !kind);
    whole.elsewhere!.links![1]!.to = { id, number, title: "What it was called before" };
  } });

  each("whoever wrote there is named with it, and a name that only looks so is not confirmed", async (_, page) => {
    const story = panel(page).getByRole("listitem");
    const said = async (words: string | RegExp) => (await story.filter({ hasText: words }).first().innerText()).replace(/\s+/g, " ");
    assert.match(await said("They were off by four."), /Mira Lund on Trello .*, changed /);
    assert.match(await said("Deleted on Trello"), /Kim Ortiz on Trello .* Deleted on Trello, .*\.$/);
    assert.match(await said("created in Todo"), /Mira Lund on Trello: created in Todo/);
    assert.match(await said("A name that only looks like it."), /Kim Ortiz, on Trello \(name not confirmed\)/);
    assert.equal(await panel(page).locator(".story").getByText("(name not confirmed)").count(), 1);
  });

  each("whoever wrote there one of two texts is named with it where both stand, and nothing asks who they are", async (session, page, id) => {
    const mira = session.board().people.find((one) => one.id === MIRA)!;
    session.board().besides(`items/${id}`, "description", "The crew asks them to wait.", { person: { ...mira, name: "Mira Lund" }, theirs: { tool: "trello", by: there("a01") } });
    await panel(page).getByText("Mira Lund on Trello wrote another description at the same time.").waitFor();
    await page.getByRole("button", { name: /^See both / }).click();
    await dialog(page).getByRole("heading", { name: "Two descriptions, written at the same time" }).waitFor();
    const said = `${(await dialog(page).innerText()).replace(/\s+/g, " ")} ${await dialog(page).getByRole("region").evaluateAll((all) => all.map((one) => one.getAttribute("aria-label")).join(" "))}`;
    assert.equal(said.split("Mira Lund on Trello").length, 5, said);
    assert.doesNotMatch(said, /, on Trello|not confirmed/);
    assert.equal(await dialog(page).getByRole("button", { name: "Keep the description of Mira Lund on Trello" }).count(), 2);
  });

  each("whoever changed a text there while somebody wrote here is named with it", async (session, page, id) => {
    await panel(page).getByRole("button", { name: "Edit" }).click();
    const box = panel(page).getByRole("textbox", { name: "Description" });
    await box.fill("Mine");
    const mira = session.board().people.find((one) => one.id === MIRA)!;
    session.board().besides(`items/${id}`, "description", "The crew asks them to wait.", { person: { ...mira, name: "Mira Lund" }, theirs: { tool: "trello", by: there("a01") } });
    await panel(page).getByText(/Somebody has changed the description while you write|changed the description/).first().waitFor();
    await box.press("Escape");
    await dialog(page).getByText(/^Mira Lund on Trello changed it while you wrote, and yours is not saved\./).waitFor();
  });

  each("Home names whoever wrote there as the work item does, and has nothing of a comment that was deleted there", async (session, page, id) => {
    // It was read a moment ago: another browser has seen nothing of it. The page that reads it may keep that only now, so Home's begins with nothing.
    await page.addInitScript(() => localStorage.clear());
    await session.open("home");
    const line = page.getByRole("region", { name: "Comments and answers" }).locator(`[data-id="${id}"]`);
    await line.waitFor();
    assert.match((await line.innerText()).replace(/\s+/g, " "), /Mira Lund on Trello “They were off by four\.”/);
    assert.equal(await line.getByText("(name not confirmed)").count(), 0);
  }, { before: (whole) => { Object.assign(whole, { assignee: "Kim Ortiz", assignee_id: KIM }); whole.comments.pop(); whole.comments[1]!.theirs!.by = there("a02"); } });

  each("somebody who is not here yet can be given work and a comment, and is asked nothing", async (session, page, id) => {
    const isOffered = async (name: string) => {
      await page.getByRole("option").first().waitFor();
      return (await page.getByRole("option", { name: new RegExp(`^${name}`) }).count()) > 0;
    };
    await press(page, "a");
    assert.ok(await isOffered("Jonas Beck"));
    await page.getByRole("option", { name: /^Jonas Beck/ }).click();
    await until(() => session.there(id).assignee_id === JONAS, "the work of Jonas");
    const why = "Jonas Beck and Mira Lund came with Trello and cannot read this board yet, so they are not here. An owner of the team can invite them.";
    await press(page, "w");
    assert.ok(!(await isOffered("Jonas Beck")), "what it waits on");
    await dialog(page).getByText(why).waitFor();
    await page.keyboard.press("Escape");
    await press(page, "Shift+Q");
    await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
    assert.ok(!(await isOffered("Mira Lund")), "whom a question asks");
    await page.getByText(why).waitFor();
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await panel(page).getByRole("button", { name: "For…" }).click();
    await page.getByRole("option", { name: /^Mira Lund/ }).click();
    await panel(page).getByText("Mira Lund is on Trello and not in the team. It waits for them until they are let in. An owner of the team can invite them.").waitFor();
    await panel(page).getByRole("textbox", { name: "Comment" }).fill("Can you try it on the 7:40?");
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await until(() => session.board().item(id).item.comments.at(-1)?.for_id === MIRA, "a comment for Mira");
  });

  each("the team's owner lets them in from the page People, as that very person", async (session, page) => {
    await panel(page).getByRole("button", { name: "For…" }).click();
    await page.getByRole("option", { name: /^Mira Lund/ }).click();
    await panel(page).getByRole("link", { name: "Invite Mira Lund" }).click();
    const known = page.getByRole("region", { name: "On Trello, and not in the team" });
    await known.getByText("miralund on Trello, 1 work item").waitFor();
    // Where the link led, and nothing was made by it.
    const invite = known.getByRole("button", { name: "Invite Mira Lund" });
    await until(() => invite.evaluate((one) => one === document.activeElement), "the focus on what invites Mira");
    assert.equal(await page.getByRole("textbox", { name: /^The link for/ }).count(), 0);
    await page.getByText("kim-ortiz on Trello").waitFor();
    // They are in one of the two lists, and not in both.
    assert.equal(await page.locator(".folks > li").filter({ hasText: "Mira Lund" }).count(), 1);
    await invite.click();
    await known.getByRole("textbox", { name: "The link for Mira Lund" }).waitFor();
    const mira = known.getByRole("listitem").filter({ hasText: "miralund" });
    await mira.getByText("Invited", { exact: true }).waitFor();
    assert.equal(await invite.count(), 0);
    await page.reload();
    await mira.getByText("Invited", { exact: true }).waitFor();
    await page.getByRole("button", { name: "Withdraw the invitation of Mira Lund" }).click();
    await invite.waitFor();
    session.board(TEAMS.large).letIn(MIRA);
    await page.getByText("jonas-b on Trello").waitFor();
    await until(async () => (await known.getByText("miralund on Trello").count()) === 0, "Mira in the team");
  }, { team: TEAMS.large });

  each("a card with another number here says its own, and why it got it", async (session, page) => {
    assert.match(await fact(page, "Trello"), /Ferry app, card 7,/);
    const line = panel(page).locator(".story .event").filter({ hasText: "renumbered" });
    assert.match(await line.innerText(), /^Brigade renumbered from 7, a number for cards on Trello, to \d+ /);
    await page.keyboard.press("Escape");
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("7004");
    await dialog(page).getByRole("option", { name: new RegExp(session.some(({ number_there }) => number_there === 7004).title.slice(0, 12)) }).waitFor();
  }, {
    before: (whole) => {
      whole.elsewhere!.number = 7;
      whole.number_there = 7004;
      whole.history.push({ at: "2026-12-28T12:00:00Z", what: `renumbered from 7 to ${whole.number}` });
    },
  });

  const marks = (by: string | undefined, at: string) => (whole: ItemWhole) => {
    whole.elsewhere!.added = { complete: true };
    whole.elsewhere!.list = "Todo";
    whole.complete_on = "trello";
    whole.history.push({ at, ...(by && { by }), what: "marked complete on Trello", theirs: { tool: "trello", ...(by && { by: there("a01") }) } });
  };
  each("a card that was marked complete there asks whether the work is done here too, and only a person says so", async (session, page, id) => {
    assert.match(await fact(page, "Trello"), /Ferry app, marked complete there, with 2 files$/);
    assert.equal(await panel(page).getByRole("region", { name: "What the card on Trello says too" }).count(), 0, "it stands at the card alone");
    const tile = page.locator(`.card[data-id="${id}"]`);
    assert.match(await tile.innerText(), /Complete on Trello\s*Bug/, "before its tags");
    const box = panel(page).getByRole("note").filter({ hasText: "Is it done here too?" });
    assert.match((await box.innerText()).replace(/\s+/g, " "), /^Mira Lund marked it complete on Trello, 2 h ago\. Is it done here too\? Yes, it is done$/);
    await box.getByRole("button", { name: "Yes, it is done" }).click();
    await panel(page).getByRole("button", { name: "Reopen" }).waitFor();
    assert.equal(await box.count(), 0);
    assert.equal(await page.evaluate(() => document.activeElement?.closest("[data-fact]")?.getAttribute("data-fact")), "Stands");
    await until(async () => session.board().held.get(id)!.whole.state === "done", "it is done");
    assert.equal(await page.getByText("Complete on Trello").count(), 0, "what is over has no sign of it");
  }, { before: marks(by("Mira Lund"), new Date(Date.now() - 2 * 3_600_000).toISOString()) });

  each("nobody is named who marked a card complete where Trello did not say who, and work that is put off asks nothing", async (_, page) => {
    const box = panel(page).getByRole("note").filter({ hasText: "Is it done here too?" });
    assert.match((await box.innerText()).replace(/\s+/g, " "), /^It was marked complete on Trello, 3 min ago\. Is it done here too\?/);
    await press(page, "Escape");
    await page.locator('.card').filter({ hasText: "Complete on Trello" }).click();
    await panel(page).locator('[data-fact="Stands"] button').click();
    await dialog(page).getByText("Later", { exact: true }).click();
    await until(async () => (await box.count()) === 0, "it asks no more");
  }, { before: (whole) => marks(undefined, new Date(Date.now() - 3 * 60_000).toISOString())(whole) });

  inEachZone(each, "a card that was deleted there is opened no more", async (_, page) => {
    assert.match(await fact(page, "Trello"), /Ferry app, deleted there on Dec 28/);
    assert.equal(await panel(page).getByRole("link", { name: /^Ferry app/ }).count(), 0);
  }, {
    before: (whole) => {
      whole.elsewhere!.stands = "deleted";
      whole.history.push({ at: "2026-12-28T12:00:00Z", by: "Brigade, on Trello", what: "deleted on Trello", theirs: { tool: "trello" } });
    },
  });
}
