// The app that the server has in its binary, on that server: a link, a sign-in, a board that others change, and who is
// let in no more. `BRIGADE_SERVER=<the binary> node --test test/server.test.ts`; `BROWSERS=chromium` is one of the three alone.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, BrowserContext, Page } from "playwright-core";
import { BROWSERS, card, chip, column, dayWords, dialog, edit, HANG, KINDS, LOADS, newContext, panel, pick, until, waiting } from "./browser.ts";
import { atTrello, BINARY, example, Real } from "./real.ts";
import { inEachZone } from "./when.ts";

for (const name of BROWSERS) {
  describe(`the app on the built server, in ${name}`, { skip: !BINARY }, () => {
    let real: Real;
    let browser: Browser;
    let files: Awaited<ReturnType<typeof example>>;
    const faults: string[] = [];
    before(async () => {
      files = await example();
      real = await Real.start(files.files.slice(0, files.board));
      browser = await KINDS[name].launch(name === "chromium" ? { args: await real.trusted() } : {});
    });
    after(async () => {
      await browser?.close();
      await real?.close();
      assert.deepEqual(faults, []);
    });

    const person = async (): Promise<{ context: BrowserContext; page: Page }> => {
      const context = await newContext(browser, { ignoreHTTPSErrors: name !== "chromium" });
      // This server ends a wait for changes after 25 seconds, and the tab asks anew. So a change that it told nobody of is not seen here:
      // the server's own tests hold that, and this one that the two fit together.
      context.setDefaultTimeout(HANG);
      context.setDefaultNavigationTimeout(LOADS);
      const page = await context.newPage();
      page.on("pageerror", (error) => faults.push(`${error.stack}`));
      page.on("console", (message) => {
        if (["error", "warning"].includes(message.type()) && !/Failed to load resource|bounce tracker/.test(message.text())) faults.push(message.text());
      });
      return { context, page };
    };

    /** Somebody new, who came by a link of a colleague's. */
    const invited = async (who: string): Promise<{ context: BrowserContext; page: Page }> => {
      const link = await real.invitation(who);
      const of = await person();
      await of.page.goto(link);
      await of.page.getByRole("heading", { name: "Join harbour on its board" }).waitFor();
      assert.ok(!of.page.url().includes("#"), "the link's secret has left the address");
      real.who = who;
      await of.page.getByRole("button", { name: "Sign in with Google" }).click();
      await of.page.locator("#main [data-id]").first().waitFor();
      await of.page.getByRole("link", { name: "Board", exact: true }).first().click();
      await of.page.locator(".board [data-id]").first().waitFor();
      return of;
    };

    test("what a session says of the work is read by somebody who has none, and goes with the session", async () => {
      const { context, page } = await invited("Rae");
      const [id, number] = ["00000000000000b2", 3];
      await column(page, "doing").locator(`[data-id="${id}"]`).click();
      const said = panel(page).locator(".at-work");
      await said.getByText(/^In “Doing” since /).waitFor();
      const session = await real.session();
      await session.says(`${number}: half of it is built.`);
      await said.getByText(`“${number}: half of it is built.”`).waitFor();
      assert.match(await said.locator("li .quiet").innerText(), /’s session, just now · In “Doing” since /);
      await session.ends();
      await until(async () => (await said.locator("li").count()) === 0, "gone with its session");
      await context.close();
    });

    test("a link, a sign-in, and the board is there and follows what members change", async () => {
      const { context, page } = await invited("Kim");
      const id = "00000000000000b2";
      await column(page, "doing").locator(`[data-id="${id}"]`).click();
      await panel(page).getByText("a screen reader reads it").waitFor();
      assert.ok(await panel(page).locator(".comment").count(), "its comments are there");
      await real.push(files.files.slice(files.board));
      // Nothing is loaded anew for it.
      await column(page, "done").locator(`[data-id="${id}"]`).waitFor();
      // Every word is looked for in the texts too, which only the server has.
      await page.goto(`${real.address}/app/${real.team}/search?words=screen+reader`);
      await card(page, id).getByText("Say which field of the sign-up form is wrong").waitFor();
      await context.close();
    });

    test("what one person does the other has, and of two who write one description each sees both texts", async () => {
      const [ann, ben] = [await invited("Ann"), await invited("Ben")];
      await ann.page.getByRole("button", { name: "New work item" }).click();
      const adds = dialog(ann.page);
      await adds.getByLabel("Title").fill("Water the plants");
      await adds.getByLabel("Description").fill("On Mondays");
      await chip(ann.page, "Tags").click();
      await ann.page.keyboard.type("office");
      await ann.page.keyboard.press("Enter");
      await adds.last().getByRole("button", { name: "Done" }).click();
      await adds.getByRole("button", { name: "Add the work item" }).click();
      const there = (page: Page, list: string) => column(page, list).locator("[data-id]", { hasText: "Water the plants" });
      await there(ben.page, "todo").click();
      await panel(ben.page).getByText("On Mondays").waitFor();
      await panel(ben.page).getByPlaceholder("Comment").fill("I am away this week");
      await panel(ben.page).getByPlaceholder("Comment").press("ControlOrMeta+Enter");
      await there(ann.page, "todo").click();
      await panel(ann.page).locator(".comment", { hasText: "I am away this week" }).waitFor();
      const ends = async () => (await column(ben.page, "todo").locator("[data-id]").allInnerTexts()).map((text) => text.includes("Water the plants"));
      await until(async () => (await ends()).at(-1) === true, "a new one comes last");
      await ann.page.keyboard.press("Alt+Shift+ArrowUp");
      await until(async () => (await ends())[0] === true, "the top of the list, for everyone");
      await ann.page.keyboard.press("z");
      await until(async () => (await ends()).at(-1) === true, "back where it was");

      await edit(ben.page, "On Fridays");
      await edit(ann.page, "On Tuesdays");
      await ann.page.keyboard.press("Escape");
      await panel(ben.page).getByText("Somebody has changed the description while you write.").waitFor();
      await ben.page.keyboard.press("Escape");
      const both = dialog(ben.page);
      await both.locator("[data-theirs=description]", { hasText: "On Tuesdays" }).waitFor();
      assert.equal(await both.locator("[data-mine=description]").inputValue(), "On Fridays");
      await both.locator("[data-mine=description]").fill("On Tuesdays and Fridays");
      await both.getByRole("button", { name: "Use mine" }).click();
      await panel(ann.page).getByText("On Tuesdays and Fridays").waitFor();

      await panel(ann.page).getByRole("button", { name: "Close work item" }).click();
      await dialog(ann.page).getByRole("option", { name: /^Done/ }).click();
      await there(ben.page, "todo").waitFor({ state: "detached" });
      await panel(ben.page).getByRole("button", { name: "Reopen" }).click();
      await there(ann.page, "todo").waitFor();
      await panel(ann.page).getByRole("button", { name: "Waits on: Nothing" }).click();
      await dialog(ann.page).getByRole("option", { name: /Ben$/ }).click();
      await dialog(ann.page).getByRole("textbox").fill("the key of the office");
      await ann.page.keyboard.press("Enter");
      // One that comes while Home is open is announced there, so it is on the other's board first.
      await there(ben.page, "todo").getByText(/^Waits on/).first().waitFor({ state: "attached" });
      await ben.page.getByRole("link", { name: "Home" }).first().click();
      await ben.page.getByRole("region", { name: "Waiting on you" }).getByText("the key of the office").waitFor();
      // Each change has the name of who made it in every member's folder, and is there once.
      const { changes } = (await real.member("changes", { after: null })) as { changes: { path: string; content: string }[] };
      const theirs = changes.map(({ content }) => JSON.parse(content)).filter(({ by }) => by === "Ann" || by === "Ben");
      assert.deepEqual(theirs.map(({ by }) => by), ["Ann", "Ben", "Ann", "Ann", "Ann", "Ben", "Ann", "Ben", "Ann"]);
      for (const { context } of [ann, ben]) await context.close();
    });

    test("what one person wrote is neither shown to nor sent as another who signs in in the same browser", async () => {
      const { context, page: nia } = await invited("Nia");
      const enters = async (who: string) => {
        const page = await context.newPage();
        await page.goto(await real.invitation(who));
        await page.getByRole("heading", { name: "Join harbour on its board" }).waitFor();
        real.who = who;
        await page.getByRole("button", { name: "Sign in with Google" }).click();
        await page.locator("#main [data-id]").first().waitFor();
        return page;
      };
      await nia.locator(".board [data-id]").first().click();
      const box = panel(nia).getByPlaceholder("Comment");
      await box.fill("Nia's own words");
      const stale = await context.newPage();
      await stale.goto(`${real.address}/app/sign-in`);
      await stale.getByText("nia@example.com").waitFor();
      // While nobody has told Nia's tab of anything, what it asks is refused. `keepalive` and all: it goes at the same moment.
      const oto = await enters("Oto");
      await oto.keyboard.press("c");
      await dialog(oto).getByRole("textbox", { name: "Title" }).fill("Of Oto");
      await oto.keyboard.press("ControlOrMeta+Enter");
      const written = async () => {
        const { changes } = (await real.member("changes", { after: null })) as { changes: { content: string }[] };
        return changes.map(({ content }) => content);
      };
      await until(async () => (await written()).some((content) => content.includes("Of Oto")), "Oto's own at the server");
      await nia.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
      assert.equal(await nia.getByText("Nia's own words").count(), 0);
      // The page as it was, brought back by hand: the server does not take its word for who it is.
      const answer = await nia.evaluate(async () => {
        const asks = (name: string, body: object, account?: string) =>
          fetch(`/app/api/${name}`, { method: "POST", headers: { "Content-Type": "application/json", "Brigade-App": "1", ...(account && { "Brigade-Account": account }) }, body: JSON.stringify(body) }).then((answer) => answer.json());
        const me = await asks("me", {});
        const team_ref = me.result.teams[0].team_ref;
        return [(await asks("board", { team_ref }, "of somebody else")).error?.code, (await asks("board", { team_ref }, me.result.account.id)).ok, me.result.teams[0].name];
      });
      assert.deepEqual(answer, ["unauthenticated", true, "Oto"]);
      assert.ok(!(await written()).some((content) => content.includes("Nia's own words")), "nobody has written it");
      // The server's own page that still says Nia: an account she adds there does not become Oto's.
      await stale.getByRole("button", { name: "Add another account" }).click();
      await stale.getByRole("button", { name: "Sign in with Google" }).click();
      await stale.getByText("Another account is signed in in this browser now.").waitFor();
      // Oto signs out there, and Nia comes back: her words are where she left them, and her tab goes on by itself.
      await oto.goto(`${real.address}/app/sign-in`);
      await oto.getByRole("button", { name: "Sign out", exact: true }).click();
      await oto.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      real.who = "Nia";
      await oto.getByRole("button", { name: "Sign in with Google" }).click();
      await oto.locator("#main").waitFor();
      await panel(nia).waitFor();
      assert.equal(await box.inputValue(), "Nia's own words");
      await context.close();
    });

    inEachZone(test, "a project's page: a doubt is answered, a mark is said, work that is done asks, and all of it is there again", async () => {
      const shared = real;
      real = await Real.start([...files.files.slice(0, files.board), ...files.projects]);
      try {
        const { context, page } = await invited("Kim");
        await page.locator(".side").getByText("Sign-up").click();
        const of = (nth: number) => page.locator(`[id="00000000000000e${nth}"]`);
        await of(1).getByText(`In doubt since ${dayWords("2026-12-07")}, after what it asks for was changed`).waitFor();
        await page.goto(`${page.url()}?since=2026-12-01`);
        await page.getByRole("link", { name: /R1 is in doubt/ }).waitFor();
        await of(1).getByRole("button", { name: "Yes, it is still so" }).click();
        await of(1).getByRole("note").waitFor({ state: "detached" });
        // What the server answers keeps who said so.
        await page.getByRole("link", { name: "R1 was said to be still so" }).waitFor();
        assert.equal(await page.getByRole("link", { name: /R1 is in doubt/ }).count(), 0);
        await of(1).getByText(/; still so on .*, said by Kim/).waitFor();
        // Given in error: the question is there again, and once it is answered anew the mark takes that answer with it.
        await page.keyboard.press("z");
        await of(1).getByText(`In doubt since ${dayWords("2026-12-07")}, after what it asks for was changed`).waitFor();
        await of(1).getByText(/still so on/).waitFor({ state: "detached" });
        await of(1).getByRole("button", { name: "Yes, it is still so" }).click();
        await of(1).getByText(/; still so on .*, said by Kim/).waitFor();
        await of(1).focus();
        await page.keyboard.press("Shift+Z");
        await dialog(page).getByRole("button", { name: /^Take it back: that it holds/ }).click();
        await page.getByText(/^With the answer on R1 goes what was said over it: that it is still so, by Kim on /).waitFor();
        await of(1).getByText("Not said", { exact: true }).waitFor();
        await of(3).focus();
        await page.keyboard.press("s");
        await pick(dialog(page).getByRole("radio", { name: "In part" }));
        await dialog(page).getByRole("textbox", { name: "What it does", exact: true }).fill("On a weekday.");
        await dialog(page).getByRole("textbox", { name: "What it does not" }).fill("On a Sunday.");
        await dialog(page).getByRole("button", { name: "Say so" }).click();
        await of(3).getByText("On a Sunday.").waitFor();
        await page.keyboard.press("Shift+R");
        await dialog(page).getByLabel("Title").fill("A name is taken in any alphabet");
        await page.keyboard.press("ControlOrMeta+Enter");
        await page.getByRole("link", { name: "R5", exact: true }).waitFor();
        // The work that serves the fourth is done, and nobody has said whether that holds.
        await of(4).locator('[data-id="00000000000000b1"]').click();
        await panel(page).focus();
        await page.keyboard.press("x");
        await dialog(page).waitFor();
        await page.keyboard.press("1");
        await page.getByRole("button", { name: "Yes, it holds" }).first().click();
        await page.goto(`${real.address}/app/${real.team}/projects/00000000000000d1`);
        await of(4).getByText("Holds", { exact: true }).waitFor();
        await of(3).getByText("On a Sunday.").waitFor();
        await page.locator("[data-requirement]").getByText("A name is taken in any alphabet").waitFor();
        await of(1).getByText("Not said", { exact: true }).waitFor();
        // A roadmap item that is put off is in no list, and is among those for later in every place that says so.
        await page.goto(`${real.address}/app/${real.team}/roadmap/00000000000000a1`);
        await panel(page).waitFor();
        await panel(page).focus();
        await page.keyboard.press("l");
        await panel(page).getByRole("button", { name: /^Stands: Put off/ }).waitFor();
        await page.getByRole("heading", { name: /^Later/ }).waitFor();
        await page.reload();
        await panel(page).getByRole("button", { name: /^Stands: Put off/ }).waitFor();
        await context.close();
      } finally {
        await real.close();
        real = shared;
      }
    });

    test("somebody with no session asks a teammate for a decision, and has the answer on their Home until it is opened", async () => {
      const [asker, asked] = [await invited("Ida"), await invited("Joe")];
      const question = "Do we print the code?";
      await column(asker.page, "todo").locator("[data-id]").first().click();
      await panel(asker.page).getByRole("button", { name: "Ask for a decision" }).click();
      const form = dialog(asker.page);
      const asks = async () => {
        await form.getByRole("textbox", { name: "The question" }).fill(question);
        await form.getByRole("button", { name: /^Whom you ask/ }).click();
        await asker.page.getByRole("option", { name: /Joe/ }).click();
        await form.getByRole("button", { name: "Add an option to choose from" }).click();
        await form.getByRole("textbox", { name: "Option 1" }).fill("Only in the mail");
        await form.getByRole("button", { name: "Recommend option 1" }).click();
        await form.getByRole("button", { name: /^Ask/ }).click();
      };
      await asks();
      const put = panel(asker.page).locator(".decision", { hasText: question });
      await put.getByText("Only in the mail").first().waitFor();
      // What is undone need not be answered, and is asked again.
      await asker.page.locator(".told").getByRole("button", { name: "Undo" }).click();
      await put.getByText("Withdrawn: it need not be answered").waitFor();
      await panel(asker.page).getByRole("button", { name: "Ask for a decision" }).click();
      await asks();
      await panel(asker.page).getByRole("button", { name: /^Waits on/ }).getByText("Joe").first().waitFor();
      // What comes to the work item that is open is before their eyes, and has no line.
      await asker.page.goto(`${real.address}/app/${real.team}/home`);
      await asker.page.locator("#main [data-id]").first().waitFor();
      await asked.page.goto(`${real.address}/app/${real.team}/home`);
      await asked.page.getByRole("button", { name: `Answer: ${question}` }).click();
      await pick(dialog(asked.page).getByRole("radio", { name: /Only in the mail/ }));
      await dialog(asked.page).getByRole("button", { name: /^Answer/ }).click();
      await dialog(asked.page).waitFor({ state: "detached" });
      const line = await waiting(asker.page, "Joe answered you: “Only in the mail”");
      await line.click();
      const answer = panel(asker.page).locator(".comment[data-version]", { hasText: "Joe" }).last();
      await until(() => answer.evaluate((one) => one === document.activeElement), "the answer has the focus");
      await asker.page.goto(`${real.address}/app/${real.team}/home`);
      await asker.page.getByRole("heading", { level: 1 }).waitFor();
      assert.equal(await asker.page.getByText("answered you").count(), 0);
      for (const { context } of [asker, asked]) await context.close();
    });

    test("an address is whole before and after the colleague beside it goes by another label", async () => {
      const colleague = await real.joins("robin");
      await real.joins("robin@example.org");
      const { context, page } = await invited("Gus");
      const names = async () => {
        await page.goto(`${real.address}/app/${real.team}/board`);
        await page.locator(".board [data-id]").first().click();
        await panel(page).getByRole("button", { name: /Assigned to/ }).first().click();
        const all = page.getByRole("option");
        await all.first().waitFor();
        return (await all.allInnerTexts()).flatMap((one) => /robin(@example\.org)?|samuel/.exec(one)?.[0] ?? []).sort();
      };
      assert.deepEqual(await names(), ["robin", "robin@example.org"]);
      await real.joins("samuel", colleague);
      assert.deepEqual(await names(), ["robin@example.org", "samuel"]);
      await context.close();
    });

    test("a requirement that is edited in place, and an edit that is put back, keep the line of the decision it names", async () => {
      const shared = real;
      const change = (path: string, body: object) => ({ path, text: JSON.stringify({ v: 1, item: path.split("/")[1], seq: Number(path.split("/")[2]!.slice(0, 9)), at: "2026-12-08T09:00:00Z", by: "dana@example.com", ...body }) });
      const [decision, demand] = ["000000a1", "000000a2"];
      const item = "items/00000000000000b2";
      real = await Real.start([...files.files.slice(0, files.board), ...files.projects,
        change(`${item}/000000090-1796720400000-${decision}.json`, { decision: { question: "Which names do we take?", options: [{ text: "Any that is written", chosen: true }], given_by: "dana@example.com", next: [] } }),
        change(`requirements/00000000000000e8/000000001-1796720400001-${demand}.json`, { requirement: { project: "00000000000000d1", label: "R8", title: "A naem is taken" }, decided: { in: item, version: decision } })]);
      try {
        const { context, page } = await invited("Kim");
        await page.locator(".side").getByText("Sign-up").click();
        const one = page.locator('[id="00000000000000e8"]');
        const isAs = async (title: string) => {
          await one.getByRole("heading", { name: title, exact: true }).waitFor();
          await one.locator(".ruled").getByText("Any that is written").waitFor();
        };
        await isAs("A naem is taken");
        await one.focus();
        await page.keyboard.press("e");
        await one.getByRole("textbox", { name: "Title of R8" }).fill("A name is taken");
        await page.keyboard.press("Enter");
        await isAs("A name is taken");
        // As the server says it, and not as this page did meanwhile.
        await page.reload();
        await isAs("A name is taken");
        await one.focus();
        await page.keyboard.press("e");
        await one.getByRole("textbox", { name: "Title of R8" }).fill("Any name is taken");
        await page.keyboard.press("Enter");
        await isAs("Any name is taken");
        await one.focus();
        await page.keyboard.press("z");
        await isAs("A name is taken");
        await page.reload();
        await isAs("A name is taken");
        await context.close();
      } finally {
        await real.close();
        real = shared;
      }
    });

    test("what changed since a day is on a project's page, and one answer confirms what was said for a release", async () => {
      const shared = real;
      const by = { by: "dana@example.com", by_id: "0123456789abcdef", session: "lead" };
      const [release, other, third, fourth] = ["00000000000000f1", "00000000000000f2", "00000000000000e3", "00000000000000e4"] as const;
      const since = { releases: [release] };
      const file = (dir: string, item: string, seq: number, minute: number, version: string, change: object) => {
        const at = new Date(Date.UTC(2026, 11, 8, 9, minute));
        const path = `${dir}/${item}/${String(seq).padStart(9, "0")}-${String(at.getTime()).padStart(13, "0")}-${version}.json`;
        return { path, text: JSON.stringify({ v: 1, item, seq, at: at.toISOString().replace(".000", ""), ...by, ...change }) };
      };
      real = await Real.start([
        ...files.files.slice(0, files.board), ...files.projects,
        file("releases", release, 1, 0, "0000003a", { release: { project: "00000000000000d1", name: "1.4" } }),
        file("releases", other, 1, 1, "0000003b", { release: { project: "00000000000000d1", name: "1.5" } }),
        file("requirements", third, 2, 2, "0000003c", { mark: { is: "holds", confirmed: false, since } }),
        file("requirements", fourth, 2, 3, "0000003d", { mark: { is: "in_part", confirmed: false, does: "The mail.", does_not: "The answer to it.", since } }),
        file("items", "00000000000000b2", 2, 4, "0000003e", { set: { waits_on: [{ release: other }] } }),
      ]);
      try {
        const { context, page } = await invited("Kim");
        const at = `${real.address}/app/${real.team}/projects/00000000000000d1?since=2026-12-01`;
        await page.goto(at);
        const of = (nth: number) => page.locator(`[id="00000000000000e${nth}"]`);
        const part = page.getByRole("region", { name: "What changed", exact: true });
        await of(3).getByText("Holds with 1.4: said for a release, not confirmed.").waitFor();
        await part.getByRole("link", { name: /R1 is in doubt/ }).waitFor();
        // The first lines are in sight, and the others at a press.
        await part.getByRole("button", { name: /^Show all/ }).click();
        await part.getByText("The project was added").waitFor();
        assert.equal(await part.getByRole("link", { name: /is new/ }).count(), 4);
        assert.equal(await part.getByRole("link", { name: /R3 was said to hold/ }).count(), 0);
        // It comes out, and the page hears of it.
        await real.push([file("releases", release, 2, 20, "0000003f", { release: { published: "2026-12-08" } })]);
        const all = page.getByRole("note").filter({ hasText: "Yes, both are so" });
        await of(3).getByText("1.4 is out. Is it so?").waitFor();
        await all.getByText("1.4 is out. R3 was said to hold with 1.4, and R4 to hold in part. Is it so?").waitFor();
        await part.getByText("1.4 came out").waitFor();
        await all.getByRole("button", { name: "Yes, both are so" }).click();
        await part.getByRole("link", { name: /R4 was said to hold in part/ }).waitFor();
        await all.waitFor({ state: "detached" });
        await page.getByRole("status").getByText("Both are confirmed for 1.4").waitFor();
        await page.reload();
        await of(4).getByText("The answer to it.").waitFor();
        await of(3).getByText("Holds", { exact: true }).waitFor();
        assert.equal(await all.count(), 0);
        // Its notes are written while it is open, and then by two at once.
        await page.goto(`${real.address}/app/${real.team}/projects/00000000000000d1/release-${release}`);
        await panel(page).getByRole("heading", { name: "Sign-up 1.4" }).waitFor();
        const notes = panel(page).getByRole("region", { name: "Its notes" });
        assert.equal(await notes.count(), 0);
        await real.push([file("releases", release, 3, 30, "00000040", { release: { notes: "**Who must act:** nobody.", over: { notes: [] } } })]);
        await notes.getByText("Who must act:").waitFor();
        await real.push([file("releases", release, 3, 31, "00000041", { release: { notes: "Nobody has to act.", over: { notes: [] } } })]);
        await notes.getByText("at the same time").waitFor();
        await notes.getByText("Nobody has to act.").waitFor();
        // Another release is what a work item waits for.
        await page.goto(`${real.address}/app/${real.team}/board/00000000000000b2`);
        await panel(page).getByRole("button", { name: "Waits on: 1.5 of Sign-up" }).waitFor();
        await context.close();
      } finally {
        await real.close();
        real = shared;
      }
    });

    test("a page is one person's, also when another signs in between its first two answers", async () => {
      const { context, page: una } = await invited("Una");
      await una.close();
      const page = await context.newPage();
      let go = () => {};
      const held = new Promise<void>((over) => (go = over));
      await page.route("**/app/api/me", async (route) => (await held, await route.continue()));
      const board = page.waitForResponse("**/app/api/board");
      await page.goto(`${real.address}/app/${real.team}/board`);
      await board;
      // Una's board is there, and who that is has not been said yet.
      const wes = await context.newPage();
      await wes.goto(await real.invitation("Wes"));
      real.who = "Wes";
      await wes.getByRole("button", { name: "Sign in with Google" }).click();
      await wes.locator("#main [data-id]").first().waitFor();
      go();
      const first = page.locator(".board [data-id]").first();
      await first.focus();
      await page.keyboard.press("i");
      const id = await first.getAttribute("data-id");
      const mine = async () => {
        const { changes } = (await real.member("changes", { after: null })) as { changes: { content: string }[] };
        return changes.map(({ content }) => JSON.parse(content)).findLast((one) => one.by === "Wes" && one.item === id);
      };
      await until(async () => (await mine()) !== undefined, "Wes's own act");
      assert.ok(!JSON.stringify(await mine()).includes("Una"), JSON.stringify(await mine()));
      await context.close();
    });

    test("who signs in or out on the server's own page is told to the tabs of the board", async () => {
      const { context, page: uma } = await invited("Uma");
      await uma.locator(".board [data-id]").first().click();
      const box = panel(uma).getByPlaceholder("Comment");
      await box.fill("Uma's own words");
      const door = await context.newPage();
      const enters = async (who: string) => {
        await door.goto(`${real.address}/app/sign-in?back=/app/sign-in`);
        real.who = who;
        await door.getByRole("button", { name: "Sign in with Google" }).click();
        await door.getByRole("heading", { name: `Hello, ${who}` }).waitFor();
      };
      // Somebody else signs in, and opens no board.
      const { context: elsewhere } = await invited("Vic");
      await elsewhere.close();
      await context.clearCookies();
      await enters("Vic");
      await uma.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
      assert.equal(await uma.getByText("Uma's own words").count(), 0);
      await door.getByRole("button", { name: "Sign out", exact: true }).click();
      await door.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      await enters("Uma");
      await panel(uma).waitFor();
      assert.equal(await box.inputValue(), "Uma's own words");
      // Her own sign-out lets go of what she wrote, for whoever sits there next.
      await door.getByRole("button", { name: "Sign out", exact: true }).click();
      await uma.getByRole("heading", { name: "You are signed out" }).waitFor();
      await until(async () => (await uma.getByText("Uma's own words").count()) === 0, "her words gone");
      await context.close();
    });

    test("an invited person invites another, and withdraws a link", async () => {
      const { context, page } = await invited("Eve");
      const invites = async (name: string) => {
        await page.goto(`${real.address}/app/${real.team}/people`);
        await page.getByLabel("Their name").fill(name);
        await page.getByRole("button", { name: "Make a link" }).click();
        return page.getByLabel(`The link for ${name}`).inputValue();
      };
      const link = await invites("Finn");
      const withdrawn = await invites("Gus");
      await page.getByRole("button", { name: "Withdraw the invitation of Gus" }).click();
      await page.getByRole("button", { name: "Withdraw the invitation of Gus" }).waitFor({ state: "detached" });
      const gus = await person();
      await gus.page.goto(withdrawn);
      await gus.page.getByRole("heading", { name: "This invitation is over" }).waitFor();
      await gus.context.close();
      const finn = await person();
      await finn.page.goto(link);
      real.who = "Finn";
      await finn.page.getByRole("button", { name: "Sign in with Google" }).click();
      await finn.page.locator("#main [data-id]").first().waitFor();
      await finn.context.close();
      await context.close();
    });

    test("somebody signed out comes back to the page they were on", async () => {
      const { context, page } = await invited("Lou");
      await page.goto(`${real.address}/app/${real.team}/board?tag=web`);
      await card(page, "00000000000000b2").waitFor();
      await context.clearCookies();
      await page.reload();
      real.who = "Lou";
      await page.getByRole("link", { name: "Sign in" }).click();
      await page.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      await page.getByRole("button", { name: "Sign in with Google" }).click();
      await card(page, "00000000000000b2").waitFor();
      assert.equal(new URL(page.url()).search, "?tag=web");
      // Another account of theirs, from the account menu.
      await page.locator(".side .account").click();
      await page.getByRole("link", { name: "Add another account" }).click();
      await page.getByRole("button", { name: "Add another account" }).click();
      real.who = "Lou-at-home";
      await page.getByRole("button", { name: "Sign in with Google" }).click();
      await page.getByText("That account is yours here too now.").waitFor();
      await page.getByRole("button", { name: "To the board" }).click();
      await page.locator("#main [data-id]").first().waitFor();
      await context.close();
    });

    test("a board with nothing on it opens for whoever asks first, and they can invite somebody", async () => {
      // What `brigade board open` brings a server that has nothing of the board (`Begin` in internal/harness/workitem/store.go).
      const text = JSON.stringify({ v: 1, seq: 1, at: "2026-12-28T12:00:00Z", by: "dana@example.com" });
      const empty = await Real.start([{ path: "lists/000000001-1798459200000-0000000a.json", text }]);
      const { context, page } = await person();
      await page.goto(await empty.own());
      await page.getByRole("button", { name: "Yes, it is mine" }).click();
      await page.getByRole("button", { name: "Sign in with Google" }).click();
      await page.getByText("You are the first one here").waitFor();
      await page.goto(`${empty.address}/app/${empty.team}/people`);
      await page.getByRole("main").getByText("dana@example.com").first().waitFor();
      assert.match(await empty.invitation("Rae"), /\/app\/join#/);
      await context.close();
      await empty.close();
    });

    test("the owner finds their Trello board and sees it as it would look here, with what is chosen of it, and nothing of it is written", async () => {
      const trello = await atTrello();
      const own = await Real.start(files.files.slice(0, files.board), undefined, { trello: trello.config });
      try {
        const { context, page } = await person();
        await page.goto(await own.own());
        own.who = "Dana";
        await page.getByRole("button", { name: "Yes, it is mine" }).click();
        await page.getByRole("button", { name: "Sign in with Google" }).click();
        await page.locator("#main [data-id]").first().waitFor();
        await page.getByRole("link", { name: "Board", exact: true }).first().click();
        const heads = async () => (await page.locator(".column h2").allTextContents()).join();
        await page.locator(".board [data-id]").first().waitFor();
        const before = await heads();
        await page.locator(".side").getByRole("link", { name: "People" }).click();
        await page.getByRole("group", { name: "Trello is on for" }).getByRole("button", { name: "Everybody" }).click();
        await page.locator(".side").getByRole("link", { name: "Lists" }).click();
        await page.getByRole("button", { name: "Bring it from Trello" }).click();
        await dialog(page).getByText("brigade@ferry.example").waitFor();
        await dialog(page).getByText(/^Kim Ortiz added Brigade on Trello/).waitFor();
        await dialog(page).getByRole("button", { name: "See how it looks here: Ferry app" }).click();
        const look = page.locator(".look");
        await look.getByRole("heading", { name: "Bring Ferry app here?" }).waitFor();
        await page.getByText("22 cards. None of them is on the board yet.").waitFor();
        await look.getByText("“Test shop login” comes, and what looks like a password in it stays on Trello.").waitFor();
        await page.locator("[data-list=ideas] .card").first().waitFor();
        await look.getByRole("button", { name: /^Where Ideas goes/ }).click();
        await dialog(page).getByRole("option", { name: "Doing" }).click();
        await page.locator("[data-list=ideas]").waitFor({ state: "detached" });
        await look.getByRole("button", { name: /^Who Jonas Beck is/ }).click();
        await dialog(page).getByRole("option", { name: /you$/ }).click();
        await look.getByRole("button", { name: /^Who Jonas Beck is: is you/ }).waitFor();
        await look.getByRole("button", { name: "Not now" }).click();
        await page.locator(".board [data-id]").first().waitFor();
        assert.equal(await heads(), before);
        assert.equal(await page.getByText("Test shop login").count(), 0);
        await context.close();
      } finally {
        await own.close();
        await trello.close();
      }
    });

    test("the owner meets who is who at the first sign-in, and whom they remove is told while their page waits", async () => {
      // One label is one computer's alone, and two computers have the other.
      for (const label of ["sam@example.com", "pat@example.com", "pat@example.com", "dana@example.com"]) await real.joins(label);
      const { context, page } = await invited("Max");
      const owner = await person();
      await owner.page.goto(await real.own());
      await owner.page.getByRole("heading", { name: "Is this your Brigade?" }).waitFor();
      real.who = "Dana";
      await owner.page.getByRole("button", { name: "Yes, it is mine" }).click();
      await owner.page.getByRole("button", { name: "Sign in with Google" }).click();
      await owner.page.locator("#main [data-id]").first().waitFor();
      await owner.page.getByRole("region", { name: "Waiting on you" }).getByText("2 questions about who is who", { exact: true }).click();
      await owner.page.getByRole("button", { name: /^Yes , it is dana@example.com/ }).click();
      // Dana owns the team, so the computer would have an owner's place: that is asked by itself.
      await dialog(owner.page).getByRole("button", { name: "Yes, it is dana@example.com’s" }).click();
      // The two stand in any order, and a press on the lower one misses when the upper one goes between its down and its up.
      await owner.page.getByRole("button", { name: /^Yes , it is dana@example.com/ }).waitFor({ state: "detached" });
      await owner.page.getByRole("button", { name: /^No, somebody new is pat@example.com/ }).click();
      await owner.page.getByRole("heading", { name: "These wait for your word" }).waitFor({ state: "detached" });
      // Somebody whom the owner invites under the name of whoever is in already is asked about, and can be a second one.
      const second = await invited("MAX");
      const mark = second.page.getByText("name not confirmed").first();
      await second.page.goto(`${real.address}/app/${real.team}/people`);
      await mark.waitFor();
      const asked = owner.page.getByRole("listitem").filter({ hasText: "invited MAX, who has signed in." });
      await asked.getByRole("button", { name: /^No, two people/ }).click();
      await asked.waitFor({ state: "detached" });
      await mark.waitFor({ state: "detached" });
      await second.context.close();
      const { people: all } = (await real.member("people", {})) as { people: { name: string; installations: unknown[] }[] };
      assert.deepEqual(all.filter(({ name }) => /dana|pat@/.test(name)).map(({ name, installations }) => `${name} ${installations.length}`).sort(), [
        "dana@example.com 2", "pat@example.com 1", "pat@example.com 1",
      ]);
      await owner.page.getByText("max@example.com").first().waitFor();
      // Who is not the owner is told who there is, and no address.
      await page.goto(`${real.address}/app/${real.team}/people`);
      await page.locator("#main").getByText("dana@example.com").first().waitFor();
      assert.equal(await page.getByText("who is who").count(), 0);
      assert.equal(await page.getByText("lou@example.com").count(), 0, "addresses are the owner's to see");
      // The owner chooses the team's picture, and whoever is in the team has it when they come back.
      const logo = await owner.page.evaluate(() => {
        const canvas = Object.assign(document.createElement("canvas"), { width: 200, height: 200 });
        const on = canvas.getContext("2d")!;
        on.fillStyle = "#0f766e";
        on.fillRect(0, 0, 200, 200);
        return canvas.toDataURL().split(",")[1]!;
      });
      await owner.page.locator("input[type=file]").setInputFiles({ name: "logo.png", mimeType: "image/png", buffer: Buffer.from(logo, "base64") });
      await dialog(owner.page).getByRole("button", { name: "Use this picture" }).click();
      const its = (page: Page) => page.getByRole("button", { name: /^Team: / }).locator(".team-picture img");
      await its(owner.page).waitFor();
      assert.equal(await page.locator("input[type=file]").count(), 0);
      await page.reload();
      await its(page).waitFor();
      assert.equal(await its(page).evaluate((img: HTMLImageElement) => img.decode().then(() => img.naturalWidth)), 128);
      // Their page has just begun a wait of 25 seconds, which is longer than a test waits: the server ends it for them.
      const gone = page.getByRole("heading", { name: /^You are not in .+ any more$/ }).waitFor();
      const removed = (await owner.page.evaluate(async (team_ref) => {
        const asked = (name: string, body: object) =>
          fetch(`/app/api/${name}`, { method: "POST", headers: { "Content-Type": "application/json", "Brigade-App": "1" }, body: JSON.stringify(body) }).then((answer) => answer.json());
        const { result } = await asked("people", { team_ref });
        const { person_id } = result.people.find(({ name }: { name: string }) => name === "Max");
        return asked("remove", { team_ref, person_id });
      }, real.team)) as { ok: boolean };
      assert.ok(removed.ok);
      await gone;
      await until(async () => (await page.locator("#main [data-id]").count()) === 0, "a page with nothing of the board");
      await owner.context.close();
      await context.close();
    });

    test("whom the owner lets in no more is offered nowhere on a page that is open, and stays named on what they have", async () => {
      const nell = await invited("Nell");
      const { context, page } = await invited("Otto");
      const [, other] = await page.locator(".board [data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset["id"]!));
      await page.goto(`${real.address}/app/${real.team}/board/${other}`);
      await panel(page).getByText("Comments and history").waitFor();
      const press = async (key: string) => {
        await panel(page).focus();
        await page.keyboard.press(key);
      };
      const nells = page.getByRole("option", { name: /^Nell/ });
      /** Whether Nell is in the list that is open. */
      const isOffered = async () => (await page.getByRole("option").first().waitFor(), (await nells.count()) > 0);
      await press("a");
      await nells.click();
      await panel(page).getByRole("button", { name: /^Assigned to: Nell/ }).waitFor();
      await press("a");
      assert.ok(await isOffered());
      // The list stays open while the owner says so.
      const { people } = (await real.member("people", {})) as { people: { person_id: string; name: string }[] };
      await real.member("remove", { person_id: people.find(({ name }) => name === "Nell")!.person_id });
      await nells.waitFor({ state: "detached" });
      assert.ok((await dialog(page).getByRole("option").count()) > 1, "the others are there");
      await page.keyboard.press("Escape");
      await panel(page).getByRole("button", { name: "For…" }).click();
      assert.ok(!(await isOffered()), "whom a comment is for");
      await page.keyboard.press("Escape");
      await press("Shift+Q");
      await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
      assert.ok(!(await isOffered()), "whom a question asks");
      await page.keyboard.press("Escape");
      await page.keyboard.press("Escape");
      await panel(page).getByRole("button", { name: /^Assigned to: Nell/ }).waitFor();
      await nell.context.close();
      await context.close();
    });

    test("a second account that signs in from somebody's own computer is marked until the owner has said who it is", async () => {
      type Listed = { people: { person_id: string; name: string }[] };
      const all = async (name: string) => ((await real.member("people", {})) as unknown as Listed).people.filter((one) => one.name === name).map(({ person_id }) => person_id);
      const signsIn = async (link: string, who: string) => {
        const of = await person();
        await of.page.goto(link);
        await of.page.getByRole("button", { name: "Yes, it is mine" }).click();
        real.who = who;
        await of.page.getByRole("button", { name: "Sign in with Google" }).click();
        await of.page.locator("#main [data-id]").first().waitFor();
        return of;
      };
      // A first account by that link is whoever the computer is, and nobody is asked.
      const ned = await signsIn(await real.own(await real.joins("ned")), "Ned");
      await ned.context.close();
      assert.equal((await all("ned")).length, 1);
      for (const [name, isYes] of [["hugo", true], ["iris", false]] as const) {
        const computer = await real.joins(name);
        const [first] = await all(name);
        // The person has an account that came by an invitation, and the owner said that the two are one.
        const work = await invited(name);
        const [guest] = (await all(name)).filter((id) => id !== first);
        await real.member("join", { person_id: guest, into: first });
        const home = await signsIn(await real.own(computer), `${name}-home`);
        await home.page.goto(`${real.address}/app/${real.team}/people`);
        const mark = home.page.getByText("name not confirmed").first();
        await mark.waitFor();
        await work.page.goto(`${real.address}/app/${real.team}/people`);
        await work.page.getByText("name not confirmed").first().waitFor();
        assert.equal((await all(name)).length, 2);
        const lines = ((await real.member("people", {})) as { waiting: { line: string; person_id: string; into?: string }[] }).waiting;
        const line = lines.find(({ into }) => into === first)!;
        assert.ok(line, "the owner is asked whether the two are one");
        if (isYes) await real.member("confirm", { lines: [line.line] });
        else await real.member("part", { person_id: line.person_id });
        await mark.waitFor({ state: "detached" });
        assert.equal((await all(name)).length, isYes ? 1 : 2);
        for (const { context } of [work, home]) await context.close();
      }
    });
  });
}
