// Builds the app: one script, one style sheet and the page that names them; the same three for the pages before the board; the
// marks and the type of the providers' buttons; and the licences of what is of others. `node build.ts` writes them to `built/`, which the server has in its binary, and `node build.ts --check` says
// whether what is there is what the sources make.

import { createHash, type Hash } from "node:crypto";
import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import * as esbuild from "esbuild";
import { PRODUCT } from "./src/product.ts";

export interface Built {
  /** The name of this build, which the page has in its `<meta>` and the server in its answers. */
  app: string;
  files: Map<string, Uint8Array>;
  /** The same as they are committed: under names that no build changes, and the page without the build's name. */
  committed: Map<string, Uint8Array>;
}

/**
 * The oldest browsers that the app is made for. `src/first.css` shows a page of its own to an older one, by two things that these can
 * do and the ones before them cannot: with another version here, look there.
 */
export const OLDEST: [name: string, version: string, called: string][] = [["chrome", "123", "Chrome or Edge"], ["firefox", "121", "Firefox"], ["safari", "17.5", "Safari"]];
const oldest = OLDEST.map(([, version, called]) => `${called} ${version}`).join(", ").replace(/, (?=[^,]*$)/, " or ");

/** The logo's set, whose own files are the mark and the tab's icon. They are committed, so a build reads them and runs no `make brand`. */
export const BRAND = join(import.meta.dirname, "../../brand");
/** The tab's icon: each screen takes the picture that was drawn for so many pixels. */
const ICONS = [16, 32];
const icon = (px: number) => `favicon/favicon-${px}.png`;

/** Every file of the logo's set that the app has in it, which are the tab's icons and those that `mark.css` names. */
async function ofTheLogo(): Promise<Map<string, Buffer>> {
  const style = await readFile(join(import.meta.dirname, "src/mark.css"), "utf8");
  const names = new Set([...ICONS.map(icon), ...[...style.matchAll(/\/brand\/([^"]+)"/g)].map(([, name]) => name!)]);
  return new Map(await Promise.all([...names].map(async (name): Promise<[string, Buffer]> => [
    name,
    await readFile(join(BRAND, name)).catch(() => {
      throw new Missing(`brand/${name} is not there, and the app shows the logo with it: \`make brand\` writes it`);
    }),
  ])));
}
class Missing extends Error {}

/** Which of them are not in what was built, as they are now. */
function notIn(built: string, logo: Map<string, Buffer>): string[] {
  const drawings = new Set([...built.matchAll(/url\((["'])data:image\/svg\+xml,(.*?)\1\)/gs)].map(([, , said]) => decodeURIComponent(said!).trim()));
  return [...logo].filter(([name, bytes]) => (name.endsWith(".svg") ? !drawings.has(bytes.toString("utf8").trim()) : !built.includes(bytes.toString("base64")))).map(([name]) => `brand/${name}`);
}

export async function build(): Promise<Built> {
  const src = join(import.meta.dirname, "src");
  const logo = await ofTheLogo();
  const { outputFiles, metafile } = await esbuild.build({
    // The paths in the metafile and in what esbuild says are from here, wherever it is run.
    absWorkingDir: import.meta.dirname,
    metafile: true,
    entryPoints: { app: join(src, "main.tsx"), "app-style": join(src, "app.css"), door: join(src, "door/main.ts"), "door-style": join(src, "door/door.css") },
    outdir: "/",
    // What the server serves beside them is named by its address.
    external: ["/app/*"],
    // The mark, which the style has in it.
    loader: { ".svg": "dataurl" },
    bundle: true,
    minify: true,
    write: false,
    format: "esm",
    target: OLDEST.map(([name, version]) => name + version),
    jsx: "automatic",
    legalComments: "none",
    define: { "process.env.NODE_ENV": '"production"' },
  });
  const bytes = (name: string) => outputFiles.find(({ path }) => path.endsWith(`/${name}`))!.contents;
  const text = async (path: string) =>
    ICONS.reduce((page, px) => page.replace(`{{icon-${px}}}`, `data:image/png;base64,${logo.get(icon(px))!.toString("base64")}`), (await readFile(join(src, path), "utf8")).replaceAll("{{product}}", PRODUCT).replaceAll("{{oldest}}", oldest));
  const named = (prefix: string, ...parts: (Uint8Array | string)[]) =>
    `${prefix}-${parts.reduce<Hash>((hash, part) => hash.update(part), createHash("sha256")).digest("hex").slice(0, 8)}`;
  const [script, style, page] = [bytes("app.js"), bytes("app-style.css"), await text("index.html")];
  const [doorScript, doorStyle, doorPage] = [bytes("door.js"), bytes("door-style.css"), await text("door/door.html")];
  const app = named("app", script, style, page);
  const door = named("door", doorScript, doorStyle);
  const marks = await Promise.all(MARKS.map(async (name): Promise<[string, Uint8Array]> => [name, await readFile(join(src, "door/files", name))]));
  const utf8 = (text: string) => new TextEncoder().encode(text);
  const files = new Map([
    ["index.html", utf8(page.replaceAll("{{app}}", app))],
    [`${app}.js`, script],
    [`${app}.css`, style],
    ["door.html", utf8(doorPage.replaceAll("{{door}}", door))],
    [`${door}.js`, doorScript],
    [`${door}.css`, doorStyle],
    ...marks,
  ]);
  const committed = new Map([
    ["index.html", utf8(page)],
    ["app.js", script],
    ["app.css", style],
    ["door.html", utf8(doorPage)],
    ["door.js", doorScript],
    ["door.css", doorStyle],
    ...marks,
    ["licences.txt", utf8(await licences(Object.keys(metafile.inputs)))],
  ]);
  return { app, files, committed };
}

/** The providers' marks and the letters of Google's button: `src/door/files/README.md` says where each is from. */
const MARKS = ["google-light.png", "google-dark.png", "microsoft.svg", "google-sans.woff2"];

/** The name, the version and the licence of every package that a file of the script is from. */
async function licences(inputs: string[]): Promise<string> {
  const packages = new Set(inputs.flatMap((path) => /^(?:.*\/)?node_modules\/(?:@[^/]+\/)?[^/]+/.exec(path)?.[0] ?? []));
  const texts: string[] = [];
  for (const path of [...packages].sort()) {
    const directory = join(import.meta.dirname, path);
    const { name, version, license } = JSON.parse(await readFile(join(directory, "package.json"), "utf8"));
    const file = (await readdir(directory)).find((name) => /^licen[cs]e(\.\w+)?$/i.test(name));
    if (!file) throw new Error(`${name} has no licence file: the script may not be given on without one`);
    const text = (await readFile(join(directory, file), "utf8")).replaceAll("\r\n", "\n").trim();
    texts.push(`${name} ${version} (${license})\n\n${text}\n`);
  }
  const font = (await readFile(join(import.meta.dirname, "src/door/files/google-sans-licence.txt"), "utf8")).replaceAll("\r\n", "\n").trim();
  texts.push(`Google Sans, of which the page for signing in has the letters of the words on Google's button (OFL-1.1)\n\n${font}\n`);
  const rule = `\n${"-".repeat(80)}\n\n`;
  return `The ${PRODUCT}'s app has these packages in its script and this typeface on one button, each under its own licence.\n${rule}${texts.join(rule)}`;
}

if (import.meta.main) {
  const out = join(import.meta.dirname, "built");
  const { committed } = await build().catch((error: Error) => {
    if (!(error instanceof Missing)) throw error;
    console.error(error.message);
    process.exit(1);
  });
  if (process.argv[2] === "--check") {
    const there = await readdir(out);
    const other = there.filter((name) => !committed.has(name));
    for (const [name, bytes] of committed) {
      const had = await readFile(join(out, name)).catch(() => undefined);
      if (!had || Buffer.compare(had, bytes) !== 0) other.push(name);
    }
    const pages = await Promise.all(["app.css", "door.css", "index.html", "door.html"].map((name) => readFile(join(out, name), "utf8").catch(() => "")));
    const changed = notIn(pages.join("\n"), await ofTheLogo());
    if (changed.length > 0) console.error(`the logo is not the one that server/app/built has: ${changed.join(", ")}: run \`make brand\` and then \`make server-app\`, and commit what they write`);
    if (other.length > 0) {
      console.error(`server/app/built is not what its sources make (${other.join(", ")}): run \`make server-app\` and commit it; if the logo may have changed, run \`make brand\` and then \`make server-app\``);
      process.exit(1);
    }
    console.log("server/app/built is what its sources make");
  } else {
    await mkdir(out, { recursive: true });
    for (const [name, bytes] of committed) {
      await writeFile(join(out, name), bytes);
      console.log(`${name}: ${bytes.length} bytes`);
    }
  }
}
