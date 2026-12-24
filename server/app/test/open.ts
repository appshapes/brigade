// How long the board takes to be there on the built server, over a line with the time to a server far away: a proxy holds
// every byte for so many milliseconds each way, and a new connection for one round trip more, as TCP's own start takes.
//
//   BRIGADE_SERVER=<a release build> node test/open.ts <a board's directory> [--each-way 29] [--tries 20] [--browser chromium]
//
// It is no test and holds nothing: the network is simulated, and the times are this machine's.

import { createHash, X509Certificate } from "node:crypto";
import { readFile, readdir } from "node:fs/promises";
import { connect, createServer, type AddressInfo, type Socket } from "node:net";
import { join, relative } from "node:path";
import { connect as connectTls } from "node:tls";
import { parseArgs } from "node:util";
import type { BrowserContext, Page } from "playwright-core";
import { KINDS } from "./browser.ts";
import { Real } from "./real.ts";

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: { "each-way": { type: "string", default: "29" }, tries: { type: "string", default: "20" }, browser: { type: "string", default: "chromium" } },
});
const eachWay = Number(values["each-way"]);
const kind = KINDS[values.browser as keyof typeof KINDS];

let bytes = 0;
const far = (port: number): Promise<string> =>
  new Promise((found) => {
    const proxy = createServer((browser) => {
      const server = connect(port, "127.0.0.1");
      const pass = (from: Socket, to: Socket, first: number) => {
        const began = performance.now() + first;
        const later = (then: () => void) => setTimeout(then, Math.max(0, began - performance.now()) + eachWay);
        from.setNoDelay(true);
        from.on("data", (part: Buffer) => {
          if (from === server) bytes += part.length;
          later(() => to.write(part));
        });
        from.on("end", () => later(() => to.end()));
        from.on("error", () => to.destroy());
      };
      pass(browser, server, 2 * eachWay);
      pass(server, browser, 0);
    }).listen(0, "127.0.0.1", () => found(`https://localhost:${(proxy.address() as AddressInfo).port}`));
    proxy.unref();
  });

const root = positionals[0]!;
const paths = (await readdir(root, { recursive: true, withFileTypes: true }))
  .filter((entry) => entry.isFile() && entry.name.endsWith(".json"))
  .map((entry) => relative(root, join(entry.parentPath, entry.name)))
  .filter((path) => !path.startsWith("people/") && !path.startsWith("."));
const files = await Promise.all(paths.sort().map(async (path) => ({ path, text: await readFile(join(root, path), "utf8") })));
const began = performance.now();
const real = await Real.start(files, far);
console.log(`${files.length} changes pushed in ${Math.round(performance.now() - began)} ms`);

/** From the address to the first card, painted. */
async function open(page: Page): Promise<number> {
  await page.addInitScript(() => {
    const seen = new Promise((found) => {
      const look = () => {
        if (document.querySelector("#main [data-id]")) requestAnimationFrame(() => setTimeout(() => found(performance.now())));
        else requestAnimationFrame(look);
      };
      look();
    });
    Object.assign(window, { seen });
  });
  await page.goto(`${real.address}/app/${real.team}/board`);
  return page.evaluate(() => (window as never as { seen: Promise<number> }).seen);
}

// Chromium keeps nothing of a server whose certificate it only puts up with, so this one's key is one it trusts.
const key = await new Promise<string>((found) => {
  const socket = connectTls({ host: "localhost", port: Number(new URL(real.address).port), rejectUnauthorized: false }, () => {
    const certificate = new X509Certificate(socket.getPeerCertificate().raw);
    found(createHash("sha256").update(certificate.publicKey.export({ type: "spki", format: "der" })).digest("base64"));
    socket.destroy();
  });
});
const launch = () => kind.launch(values.browser === "chromium" ? { args: [`--ignore-certificate-errors-spki-list=${key}`] } : {});
const context = { ignoreHTTPSErrors: true, viewport: { width: 1440, height: 900 } };
let signedIn: Awaited<ReturnType<BrowserContext["storageState"]>>;
{
  const browser = await launch();
  const page = await (await browser.newContext(context)).newPage();
  await page.goto(await real.invitation("Kim"));
  await page.getByRole("button", { name: "Continue with Google" }).click();
  await page.locator("#main [data-id]").first().waitFor();
  signedIn = await page.context().storageState();
  await browser.close();
}

const times = { "nothing cached": [] as number[], "script and style cached": [] as number[] };
const sizes: number[] = [];
for (let nth = 0; nth < Number(values.tries); nth++) {
  const browser = await launch();
  const of = await browser.newContext({ ...context, storageState: signedIn });
  const page = await of.newPage();
  bytes = 0;
  times["nothing cached"].push(await open(page));
  sizes.push(bytes);
  await page.close();
  // Its connections are gone as well, as they are when somebody comes back later.
  await new Promise((over) => setTimeout(over, 300));
  times["script and style cached"].push(await open(await of.newPage()));
  await browser.close();
}
const at = (all: number[], part: number) => all.toSorted((a, b) => a - b)[Math.min(all.length - 1, Math.ceil(all.length * part) - 1)]!;
console.log(`${values.browser}, ${eachWay} ms each way, ${values.tries} tries, ${Math.round(at(sizes, 0.5) / 1000)} KB for the first`);
for (const [name, all] of Object.entries(times)) console.log(`${name}: median ${at(all, 0.5).toFixed(0)} ms, 90 of 100 within ${at(all, 0.9).toFixed(0)} ms, at most ${Math.max(...all).toFixed(0)} ms`);
await real.close();
process.exit();
