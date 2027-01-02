// The pages before the board, on the stand-in: signing in, a link, and what is said when either came to nothing.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { after, before, beforeEach, describe, test } from "node:test";
import type { Page } from "playwright-core";
import type { Refusal } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const ends_at = "2027-01-01T17:00:00Z";
const refused = (reason: Refusal["details"] extends infer D | undefined ? (D extends { reason?: infer R } ? R : never) : never): Refusal => ({ code: "conflict", message: "This link lets nobody in.", retryable: false, details: { reason } });
const LINKS = new Map<string, unknown>([
  ["invited", { team_name: "Harbour Lane", name: "Jonas Weber", by: { name: "Mara Lindqvist" }, ends_at }],
  ["invited-by-one-who-waits", { team_name: "Harbour Lane", name: "Jonas Weber", by: { name: "bob", waits: true }, ends_at }],
  ["own", { team_name: "Harbour Lane", ends_at, installation: { human_label: "jonas", joined_at: "2026-12-01T09:00:00Z" } }],
  ["used", refused("link_used")],
  ["over", refused("link_over")],
  ["unknown", refused("link_ended")],
]);
const google = { title: "Google", why: "The server's own sentence." };

/** Every page there is: how somebody comes to it, its title, and the one clear thing to do there. */
const PAGES: { name: string; path: string; said?: object; signedIn?: boolean; title: string; first: string }[] = [
  { name: "signing in", path: "sign-in", title: "Sign in to your team’s board", first: "Sign in with Google" },
  { name: "somebody signed in", path: "sign-in", signedIn: true, title: "Hello, Kim Ortiz", first: "To the board" },
  { name: "an invitation", path: "join#invited", title: "Join Harbour Lane on its board", first: "Sign in with Google" },
  { name: "a member's own link", path: "join#own", title: "Is this your Brigade?", first: "Yes, it is mine" },
  { name: "a link that was used", path: "join#used", title: "This invitation has been used", first: "Sign in" },
  { name: "a link that is over", path: "join#over", title: "This invitation is over", first: "Copy a line to send them" },
  { name: "a link nobody knows", path: "join#unknown", title: "This link lets nobody in any more", first: "Copy a line to send them" },
  { name: "a page of a link with none", path: "join", title: "Open your link once more", first: "" },
  { name: "a sign-in that was stopped", path: "signed-in/google", said: { is: "stopped", waits: true, ...google }, title: "You are not signed in yet", first: "Sign in with Google" },
  { name: "one that took too long", path: "signed-in/google", said: { is: "begin_again", ...google }, title: "Let us begin again", first: "Sign in with Google" },
  { name: "an account that was not added", path: "signed-in/google", said: { is: "stopped", was: "add", ...google }, title: "That account was not added", first: "Go on" },
  { name: "a member's own link that was stopped", path: "signed-in/google", said: { is: "stopped", was: "own", ...google }, title: "You are not signed in yet", first: "" },
  { name: "a member's own link with another account", path: "signed-in/google", said: { is: "other_account", was: "own", ...google, why: "Your installation is another account's." }, title: "This link goes with another account", first: "Sign in with that one" },
  { name: "the last owner's own link with somebody else's account", path: "signed-in/google", said: { is: "is_two_persons", was: "own", ...google, why: "The team has one owner, and only the computer that this link comes from says who that is. You signed in as somebody else in the team, so the computer would have become theirs, and nobody would own the team." }, title: "The team would have no owner left", first: "Sign in without the link" },
  { name: "an account no team knows", path: "signed-in/google", said: { is: "unknown_account", who: "jonas@example.com", ...google }, title: "No team here knows this account yet", first: "Sign in with Google" },
  { name: "an account that is not taken", path: "signed-in/microsoft", said: { is: "account_not_taken", ...google }, title: "This account cannot be used here", first: "Sign in with Google" },
  { name: "a provider that does not answer", path: "signed-in/google", said: { is: "unavailable", ...google }, title: "You could not be signed in just now", first: "Sign in with Google" },
  { name: "a reason this page has no words for", path: "signed-in/google", said: { is: "something_new", ...google }, title: "You are not signed in yet", first: "Sign in with Google" },
  { name: "an address with nothing at it", path: "signed-in/google", said: { is: "not_there" }, title: "There is nothing at this address", first: "To the board" },
];

for (const name of BROWSERS) {
  describe(`before the board, in ${name}`, () => {
    let on: Session;
    let axe: string;
    before(async () => {
      axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
      on = await Session.start({ browser: await KINDS[name].launch() });
    });
    after(async () => {
      await on.end();
      await on.browser.close();
    });
    beforeEach(() => {
      on.server.switches.door.links = new Map(LINKS) as never;
      on.server.switches.door.said = undefined;
      on.server.switches.signedOut = true;
      on.server.forgets();
    });
    const go = async (page: Page, path: string) => {
      // The same page with another link after its "#" would be the same document.
      await page.goto("about:blank");
      await page.goto(`${on.server.address}/app/${path}`);
      await page.locator("main h1").waitFor();
    };
    const title = (page: Page) => page.locator("main h1").innerText();
    const providers = (page: Page) => page.locator(".way").allInnerTexts();

    for (const colorScheme of ["light", "dark"] as const) {
      withEachLetters(test, `every page says what it is, has one clear thing to do, and has names and contrast, ${colorScheme}`, async () => {
        const page = await on.another({ colorScheme });
        for (const { name, path, said, signedIn, title: has, first } of PAGES) {
          on.server.switches.door.said = said;
          on.server.switches.signedOut = !signedIn;
          await go(page, path);
          // `text-wrap` breaks lines, and says so in Firefox.
          assert.equal((await title(page)).replace(/\s+/g, " "), has, name);
          assert.equal(await page.title(), `${has} · Brigade Board`, name);
          assert.equal((await page.getByRole("button").first().innerText({ timeout: 1000 }).catch(() => "")).trim(), first, name);
          assert.ok((await page.locator(".deeds .first").count()) <= 1, name);
          await page.evaluate(`window.axe || (() => { ${axe} })()`);
          const faults = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as { id: string; nodes: { html: string }[] }[];
          assert.deepEqual(faults.map(({ id, nodes }) => `${name}: ${id}: ${nodes[0]?.html}`), []);
        }
      });
    }

    withEachLetters(test, "on a phone nothing is wider than the page, and every button is large enough for a thumb", async () => {
      const page = await on.another({ viewport: { width: 320, height: 640 } });
      for (const { name, path, said, signedIn } of PAGES) {
        on.server.switches.door.said = said;
        on.server.switches.signedOut = !signedIn;
        await go(page, path);
        assert.ok((await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)) <= 0, name);
        for (const button of await page.locator(".way, .deeds button").all()) assert.ok((await button.boundingBox())!.height >= 44, name);
      }
    });

    test("only the providers that the server has are there, and one alone does not read as a choice", async () => {
      const { door } = on.server.switches;
      const had = door.providers;
      await go(on.page, "sign-in");
      assert.deepEqual(await providers(on.page), ["Sign in with Google", "Sign in with Microsoft"]);
      await on.page.getByText("With Microsoft, use your work or school account.").waitFor();
      // One that takes everybody's account at Microsoft does not send anybody away from it.
      door.providers = [{ name: "microsoft", title: "Microsoft" }];
      await go(on.page, "sign-in");
      assert.deepEqual(await providers(on.page), ["Sign in with Microsoft"]);
      assert.equal(await on.page.getByText(/work or school/).count(), 0);
      assert.ok(!/\bor\b|choose|either/i.test(await on.page.locator(".words, .ways").allInnerTexts().then((all) => all.join(" "))));
      door.providers = had;
    });

    test("nothing is asked of any provider before its button is pressed, and the marks and the letters are the server's own", async () => {
      const asked: string[] = [];
      const page = await on.another();
      page.on("request", (request) => asked.push(request.url()));
      await go(page, "sign-in");
      await page.waitForLoadState("networkidle");
      assert.ok(asked.every((url) => url.startsWith(`${on.server.address}/app/`)), asked.join("\n"));
      assert.ok(!asked.some((url) => url.includes("/provider/")));
      assert.ok(await page.evaluate(async () => (await document.fonts.load('500 16px "Google Sans"')).length > 0), "the letters of Google's button");
      for (const mark of await page.locator(".way img").all()) assert.ok(await mark.evaluate((image: HTMLImageElement) => image.complete && image.naturalWidth > 0));
      await page.getByRole("button", { name: "Sign in with Google" }).click();
      await page.getByRole("heading", { name: "The provider" }).waitFor();
      assert.equal(page.url(), `${on.server.address}/provider/google`);
    });

    test("an invitation says when nobody has confirmed who made it, and says nothing of it else", async () => {
      const page = await on.another();
      const doubt = page.getByText("Not sure who that is? No owner of the team has confirmed that name yet. Ask whoever sent you the link before you sign in.");
      await go(page, "join#invited-by-one-who-waits");
      await page.getByText("Somebody called bob invited you").waitFor();
      await doubt.waitFor();
      const other = await on.another();
      await go(other, "join#invited");
      await other.getByText("Mara Lindqvist invited you").waitFor();
      assert.equal(await other.getByText("Not sure who that is?").count(), 0);
    });

    test("the secret of a link leaves the address, and the sign-in goes on without it once it was stopped", async () => {
      const page = await on.another();
      await go(page, "join#invited");
      assert.ok(!page.url().includes("#"));
      await page.getByText("Mara Lindqvist invited you").waitFor();
      await page.getByRole("button", { name: "Sign in with Google" }).click();
      await page.getByRole("heading", { name: "The provider" }).waitFor();
      on.server.switches.door.said = { is: "stopped", waits: true, ...google };
      await go(page, "signed-in/google");
      await page.getByText("your invitation still waits for you").waitFor();
      await page.getByText("The invitation is for Jonas Weber, to the board of Harbour Lane.").waitFor();
      // Loaded anew, the page is the invitation's own, and the address has nothing of the provider's.
      on.server.switches.door.said = undefined;
      assert.equal(new URL(page.url()).pathname + new URL(page.url()).search, "/app/join");
      await page.reload();
      await page.getByRole("heading", { name: "Join Harbour Lane on its board" }).waitFor();
      const asks: string[] = [];
      page.on("request", (request) => request.url().endsWith("/api/sign-in") && asks.push(request.postData()!));
      await page.getByRole("button", { name: "Sign in with Microsoft" }).click();
      await page.getByRole("heading", { name: "The provider" }).waitFor();
      assert.deepEqual(asks.map((body) => JSON.parse(body)), [{ again: true, provider: "microsoft" }]);
    });

    test("a page that has waited too long says so to whoever was invited, and signs in whoever was not", async () => {
      const page = await on.another();
      on.server.switches.door.said = { is: "stopped", waits: true, ...google };
      // Nothing is known of what it was for: that is the server's answer after ten minutes.
      on.server.forgets();
      await go(page, "signed-in/google");
      await page.getByRole("button", { name: "Sign in with Google" }).click();
      await page.getByRole("alert").getByText("Open the link of your invitation once more").waitFor();
      on.server.switches.door.said = { is: "begin_again", ...google };
      await go(page, "signed-in/google");
      await page.getByText("You came by an invitation?").waitFor();
      await page.getByRole("button", { name: "Sign in with Google" }).click();
      await page.getByRole("heading", { name: "The provider" }).waitFor();
    });

    test("a link that is pasted on the page of a stopped sign-in is opened, and leaves the address", async () => {
      const page = await on.another();
      on.server.switches.door.said = { is: "stopped", waits: true, ...google };
      await go(page, "signed-in/google");
      assert.equal(new URL(page.url()).pathname, "/app/join");
      on.server.switches.door.said = undefined;
      await page.evaluate(() => void (location.hash = "#invited"));
      await page.getByRole("heading", { name: "Join Harbour Lane on its board" }).waitFor();
      assert.ok(!page.url().includes("#"));
    });

    test("an invitation that ended while its reader was at the provider is not said to wait", async () => {
      const page = await on.another();
      on.server.switches.door.said = { is: "stopped", waits: true, ...google };
      on.server.switches.failing.set("link", { code: "conflict", message: "It is over.", retryable: false, details: { reason: "link_over" } });
      await go(page, "signed-in/google");
      assert.equal(await title(page), "This invitation is over");
      // Nor is it gone on with while nobody can say whose it is.
      on.server.switches.failing.set("link", { code: "unavailable", message: "The server is moving.", retryable: true });
      await go(page, "signed-in/google");
      assert.equal(await title(page), "The board does not answer just now");
      on.server.switches.failing.delete("link");
    });

    test("a page with no link says so, and one that could not ask says that", async () => {
      const page = await on.another();
      on.server.forgets();
      await go(page, "join");
      assert.equal(await title(page), "Open your link once more");
      await page.getByText("You made it yourself, with brigade board open?").waitFor();
      on.server.switches.failing.set("link", { code: "unavailable", message: "The server is moving.", retryable: true });
      await go(page, "join");
      assert.equal(await title(page), "The board does not answer just now");
      on.server.switches.failing.delete("link");
      // It tries again by itself, and nobody opens the link a second time.
      await page.getByRole("heading", { name: "Open your link once more" }).waitFor();
    });

    test("by the keyboard alone somebody says that a link is not theirs, and it is worth nothing then", async () => {
      const page = await on.another();
      await go(page, "join#own");
      const tab = name === "webkit" ? "Alt+Tab" : "Tab";
      await page.keyboard.press(tab);
      await page.keyboard.press(tab);
      assert.equal(await page.evaluate(() => document.activeElement?.textContent), "No");
      await page.keyboard.press("Enter");
      await page.getByRole("heading", { name: "Nobody was signed in" }).waitFor();
      // Whoever hears the page is taken to what it says now.
      assert.equal(await page.evaluate(() => document.activeElement?.tagName), "H1");
      assert.ok(!on.server.switches.door.links.has("own"));
    });

    test("what a server says no to is said, and one more try does it", async () => {
      const page = await on.another();
      on.server.switches.failing.set("providers", { code: "unavailable", message: "The server is moving.", retryable: true });
      await go(page, "sign-in");
      assert.equal(await title(page), "The board does not answer just now");
      await page.getByRole("button", { name: "Try now" }).click();
      await page.getByText("There is no answer yet.").waitFor();
      on.server.switches.failing.delete("providers");
      await page.getByRole("button", { name: "Try now" }).click();
      await page.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      on.server.switches.failing.set("sign-in", { code: "unavailable", message: "Google could not be reached.", retryable: true });
      await page.getByRole("button", { name: "Sign in with Google" }).press("Enter");
      await page.getByRole("alert").getByText("Google could not be reached.").waitFor();
      // The keyboard is where it was, once the button can be pressed again.
      assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Sign in with Google");
      on.server.switches.failing.delete("sign-in");
    });

    test("whoever was never signed in here comes to the sign-in, and whoever was is told that they are signed out", async () => {
      const page = await on.another();
      await page.goto("about:blank");
      await page.goto(`${on.server.address}/app/`);
      await page.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      await page.getByText("Here for the first time? Somebody in your team sends you a link.").waitFor();
      assert.equal(new URL(page.url()).search, "?back=%2Fapp%2F");
      // The way back leads out of the app, and not to a page that sends them here again.
      await page.goBack();
      assert.equal(page.url(), "about:blank");
      on.server.switches.signedOut = false;
      await page.goto(`${on.server.address}/app/`);
      await page.locator("#main").waitFor();
      on.server.switches.signedOut = true;
      await page.goto(`${on.server.address}/app/`);
      await page.getByRole("heading", { name: "You are signed out" }).waitFor();
      assert.equal(await page.getByRole("link", { name: "Sign in" }).getAttribute("href"), "/app/sign-in?back=%2Fapp%2F");
    });

    test("whoever signs out can sign in as somebody else on the same page", async () => {
      const page = await on.another();
      on.server.switches.signedOut = false;
      await go(page, "sign-in");
      await page.getByRole("button", { name: "Sign out", exact: true }).click();
      await page.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      const [request] = await Promise.all([page.waitForRequest(/api\/sign-in$/), page.getByRole("button", { name: "Sign in with Google" }).click()]);
      assert.equal(request.headers()["brigade-account"], undefined, "it is not asked as the one who left");
      await page.getByRole("heading", { name: "The provider" }).waitFor();
    });

    const THOUGHT = "Half a thought";
    const keeps = (page: Page) => page.evaluate((text) => Object.values(localStorage).some((kept) => String(kept).includes(text)), THOUGHT);
    /** A page of somebody who has written on the board and not sent it, where they sign out. */
    const wrote = async (): Promise<Page> => {
      const page = await on.another();
      on.server.switches.signedOut = false;
      await on.open(`board/${on.some(({ list }) => list === "todo").id}`, TEAMS.ours, page);
      await page.locator(".beside").getByPlaceholder("Comment").fill(THOUGHT);
      await until(() => keeps(page), "the text is kept");
      await go(page, "sign-in");
      return page;
    };

    test("whoever signs out here is signed out when the answer is lost, and what they wrote on the board is gone", async () => {
      const page = await wrote();
      await page.route("**/app/api/sign-out", async (route) => (await route.fetch(), await route.abort()));
      await page.getByRole("button", { name: "Sign out", exact: true }).click();
      await page.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      assert.equal(await keeps(page), false);
    });

    test("nobody knows whether they are signed out until the server says it, and then what they wrote is gone, also by way of an invitation", async () => {
      const page = await wrote();
      await page.route("**/app/api/sign-out", async (route) => (await route.fetch(), await route.abort()));
      await page.route("**/app/api/me", (route) => route.abort());
      await page.getByRole("button", { name: "Sign out", exact: true }).click();
      await page.getByText("The server could not be reached.").waitFor();
      // A minute and more after that they look at something that the server tells anybody.
      await page.evaluate(() => localStorage.setItem("brigade-leaving", localStorage.getItem("brigade-leaving")!.replace(/^\d+/, (at) => String(Number(at) - 120_000))));
      await page.getByRole("button", { name: "Add another account" }).click();
      await page.getByRole("button", { name: "Sign in with Google" }).waitFor();
      assert.ok(await keeps(page), "what anybody is told says nothing of who is signed in");
      await page.unrouteAll();
      await go(page, "join#invited");
      assert.equal(await keeps(page), false);
      assert.equal(await page.evaluate(() => localStorage.getItem("brigade-leaving")), null);
    });

    test("whoever signs out everywhere where they are signed out already is not told that it was done", async () => {
      const page = await wrote();
      on.server.switches.signedOut = true;
      await page.getByRole("button", { name: "Sign out everywhere" }).click();
      await page.getByText("Sign in to go on.").waitFor();
      assert.equal(await page.getByRole("heading", { name: "Sign in to your team’s board" }).count(), 0);
      assert.equal(await keeps(page), false);
      // Nor when the press did not arrive, which looks the same from here as an answer that was lost.
      await page.route("**/app/api/sign-out", (route) => route.abort());
      await page.getByRole("button", { name: "Sign out everywhere" }).click();
      await page.getByText("You are signed out here. Nobody knows whether you are everywhere else: sign in, and press it once more.").waitFor();
    });

    test("whoever the server could not sign out, and is signed in still, keeps what they wrote, also when the sign-in runs out after that", async () => {
      const page = await wrote();
      const broke = { ok: false, protocol_version: "1", error: { code: "internal", message: "Something broke.", retryable: false } };
      await page.route("**/app/api/sign-out", (route) => route.fulfill({ status: 400, json: broke }));
      await page.getByRole("button", { name: "Sign out", exact: true }).click();
      await page.getByText("Something broke.").waitFor();
      on.server.switches.signedOut = true;
      await go(page, "sign-in");
      await page.getByRole("heading", { name: "Sign in to your team’s board" }).waitFor();
      assert.ok(await keeps(page));
    });


    test("whoever chose the dark in the app has these pages dark as well", async () => {
      const page = await on.another({ colorScheme: "light" });
      await go(page, "sign-in");
      const ground = () => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
      const light = await ground();
      await page.evaluate(() => localStorage.setItem("brigade-theme", "dark"));
      await go(page, "sign-in");
      assert.notEqual(await ground(), light);
      assert.ok(await page.locator(".way.google .dark").isVisible());
      assert.ok(!(await page.locator(".way.google .light").isVisible()));
    });

    withEachLetters(test, "the drawing has its shadow and its grey in every browser", async () => {
      // To take a picture Playwright gives the page a style, which our own policy refuses. The other tests hold the policy.
      const page = await on.another({ viewport: { width: 1440, height: 900 }, bypassCSP: true });
      const reads = await on.another();
      // What the browser drew, and not what the style says: Safari knows a filter of a style on a part of a drawing, and draws none.
      const drew = async (clip: { x: number; y: number; width: number; height: number }) =>
        reads.evaluate(async (png) => {
          const image = new Image();
          image.src = `data:image/png;base64,${png}`;
          await image.decode();
          const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height }).getContext("2d")!;
          canvas.drawImage(image, 0, 0);
          const { data } = canvas.getImageData(0, 0, image.width, image.height);
          let [light, colour] = [0, 0];
          for (let at = 0; at < data.length; at += 4) {
            const [red, green, blue] = [data[at]!, data[at + 1]!, data[at + 2]!];
            light += (red + green + blue) / 3 / (data.length / 4);
            colour = Math.max(colour, Math.max(red, green, blue) - Math.min(red, green, blue));
          }
          return { light, colour };
        }, (await page.screenshot({ clip })).toString("base64"));
      const under = async () => {
        const up = (await page.locator(".drawn [filter='url(#lifts)']").first().boundingBox())!;
        return { x: up.x + 30, y: up.y + up.height + 4, width: up.width - 60, height: 16 };
      };
      const faces = async () => (await page.locator(".drawn .d-face[cy='40']").first().boundingBox())!;
      for (const [path, isStill] of [["sign-in", false], ["join#over", true]] as const) {
        await go(page, path);
        const [below, face] = [await under(), await faces()];
        const [shaded, { colour }] = [await drew(below), await drew(face)];
        // A pale colour is one as well: a face that is only faded has 25.
        assert.equal(colour < 18, isStill, `${path}: a face has a colour of ${colour}`);
        await page.locator(".drawn [filter='url(#lifts)']").evaluateAll((all) => all.forEach((one) => one.removeAttribute("filter")));
        const plain = await drew(below);
        assert.ok(plain.light - shaded.light > 5, `${path}: under the card it is ${shaded.light}, and ${plain.light} with no shadow`);
      }
    });
  });
}
