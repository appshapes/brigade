// The app that the server has in its binary, on that server: a link, a sign-in, a board that others change, and who is
// let in no more. `BRIGADE_SERVER=<the binary> node --test test/server.test.ts`; `BROWSERS=chromium` is one of the three alone.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, BrowserContext, Page } from "playwright-core";
import { BROWSERS, card, column, KINDS, panel, until } from "./browser.ts";
import { BINARY, example, Real } from "./real.ts";

for (const name of BROWSERS) {
  describe(`the app on the built server, in ${name}`, { skip: !BINARY }, () => {
    let real: Real;
    let browser: Browser;
    let files: Awaited<ReturnType<typeof example>>;
    const faults: string[] = [];
    before(async () => {
      files = await example();
      real = await Real.start(files.files.slice(0, files.board));
      browser = await KINDS[name].launch();
    });
    after(async () => {
      await browser?.close();
      await real?.close();
      assert.deepEqual(faults, []);
    });

    const person = async (): Promise<{ context: BrowserContext; page: Page }> => {
      const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 900 } });
      context.setDefaultTimeout(10_000);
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
      await of.page.getByRole("heading", { name: "invited you to the board of harbour" }).waitFor();
      assert.ok(!of.page.url().includes("#"), "the link's secret has left the address");
      real.who = who;
      await of.page.getByRole("button", { name: "Continue with Google" }).click();
      await of.page.locator("#main [data-id]").first().waitFor();
      return of;
    };

    test("a link, a sign-in, and the board is there and follows what members change", async () => {
      const { context, page } = await invited("Kim");
      const id = "00000000000000b2";
      await column(page, "doing").locator(`[data-id="${id}"]`).click();
      await panel(page).getByText("a screen reader reads it").waitFor();
      assert.ok(await panel(page).locator(".comment").count(), "its comments are there");
      await real.push(files.files.slice(files.board));
      // Nothing is loaded anew for it.
      await column(page, "done").locator(`[data-id="${id}"]`).waitFor();
      // This server takes no change of a work item yet, and says so.
      await panel(page).getByRole("button", { name: "Close work item" }).click();
      await page.getByText("The app shows the board and does not change a work item yet.").waitFor();
      await column(page, "done").locator(`[data-id="${id}"]`).waitFor();
      // Every word is looked for in the texts too, which only the server has.
      await page.goto(`${real.address}/app/${real.team}/search?words=screen+reader`);
      await card(page, id).getByText("Say which field of the sign-up form is wrong").waitFor();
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
      await page.getByRole("heading", { name: "Sign in to the Brigade Board" }).waitFor();
      await page.getByRole("button", { name: "Continue with Google" }).click();
      await card(page, "00000000000000b2").waitFor();
      assert.equal(new URL(page.url()).search, "?tag=web");
      // Another account of theirs, from the account menu.
      await page.locator("details.account summary").click();
      await page.getByRole("link", { name: "Add another account" }).click();
      await page.getByRole("button", { name: "Add another account" }).click();
      real.who = "Lou-at-home";
      await page.getByRole("button", { name: "Continue with Google" }).click();
      await page.getByText("That account is yours here too now.").waitFor();
      await page.getByRole("button", { name: "To the board" }).click();
      await page.locator("#main [data-id]").first().waitFor();
      await context.close();
    });

    test("whom the owner removes is told within a second", async () => {
      const { context, page } = await invited("Max");
      const owner = await person();
      await owner.page.goto(await real.own());
      await owner.page.getByRole("heading", { name: "Is this your Brigade?" }).waitFor();
      real.who = "Dana";
      await owner.page.getByRole("button", { name: "Yes, it is mine" }).click();
      await owner.page.getByRole("button", { name: "Continue with Google" }).click();
      await owner.page.locator("#main [data-id]").first().waitFor();
      await owner.page.goto(`${real.address}/app/${real.team}/people`);
      await owner.page.getByText("max@example.com").waitFor();
      // Who is not the owner is told who there is, and no address.
      await page.goto(`${real.address}/app/${real.team}/people`);
      await page.locator("#main").getByText("dana@example.com").first().waitFor();
      assert.equal(await page.getByText("lou@example.com").count(), 0, "addresses are the owner's to see");
      const gone = page.getByRole("heading", { name: "You are signed out here" }).waitFor().then(() => Date.now());
      const people = (await owner.page.evaluate(async (team_ref) => {
        const asked = (name: string, body: object) =>
          fetch(`/app/api/${name}`, { method: "POST", headers: { "Content-Type": "application/json", "Brigade-App": "1" }, body: JSON.stringify(body) }).then((answer) => answer.json());
        const { result } = await asked("people", { team_ref });
        const { person_id } = result.people.find(({ name }: { name: string }) => name === "Max");
        const removed = await asked("remove", { team_ref, person_id });
        return { at: Date.now(), removed };
      }, real.team)) as { at: number; removed: { ok: boolean } };
      assert.ok(people.removed.ok);
      assert.ok((await gone) - people.at < 1000, "within a second");
      await until(async () => (await page.locator("#main [data-id]").count()) === 0, "a page with nothing of the board");
      await owner.context.close();
      await context.close();
    });
  });
}
