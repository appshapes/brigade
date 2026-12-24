// Builds the app: one script, one style sheet, the page that names them, and the licences of what the script has of
// others. `node build.ts` writes them to `built/`, which the server has in its binary, and `node build.ts --check` says
// whether what is there is what the sources make.

import { createHash } from "node:crypto";
import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import * as esbuild from "esbuild";

export interface Built {
  /** The name of this build, which the page has in its `<meta>` and the server in its answers. */
  app: string;
  files: Map<string, Uint8Array>;
  /** The same as they are committed: under names that no build changes, and the page without the build's name. */
  committed: Map<string, Uint8Array>;
}

export async function build(): Promise<Built> {
  const src = join(import.meta.dirname, "src");
  const { outputFiles, metafile } = await esbuild.build({
    // The paths in the metafile and in what esbuild says are from here, wherever it is run.
    absWorkingDir: import.meta.dirname,
    metafile: true,
    entryPoints: [join(src, "main.tsx"), join(src, "app.css")],
    outdir: "/",
    bundle: true,
    minify: true,
    write: false,
    format: "esm",
    target: ["chrome123", "firefox121", "safari17.5"],
    jsx: "automatic",
    legalComments: "none",
    define: { "process.env.NODE_ENV": '"production"' },
  });
  const bytes = (end: string) => outputFiles.find(({ path }) => path.endsWith(end))!.contents;
  const [script, style] = [bytes(".js"), bytes(".css")];
  const page = await readFile(join(src, "index.html"), "utf8");
  const hash = createHash("sha256").update(script).update(style).update(page).digest("hex").slice(0, 8);
  const app = `app-${hash}`;
  const files = new Map([
    ["index.html", new TextEncoder().encode(page.replaceAll("{{app}}", app))],
    [`${app}.js`, script],
    [`${app}.css`, style],
  ]);
  const committed = new Map([
    ["index.html", new TextEncoder().encode(page)],
    ["app.js", script],
    ["app.css", style],
    ["licences.txt", new TextEncoder().encode(await licences(Object.keys(metafile.inputs)))],
  ]);
  return { app, files, committed };
}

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
  const rule = `\n${"-".repeat(80)}\n\n`;
  return `The Brigade Board's app has these packages in its script, each under its own licence.\n${rule}${texts.join(rule)}`;
}

if (import.meta.main) {
  const out = join(import.meta.dirname, "built");
  const { committed } = await build();
  if (process.argv[2] === "--check") {
    const there = await readdir(out);
    const other = there.filter((name) => !committed.has(name));
    for (const [name, bytes] of committed) {
      const had = await readFile(join(out, name)).catch(() => undefined);
      if (!had || Buffer.compare(had, bytes) !== 0) other.push(name);
    }
    if (other.length > 0) {
      console.error(`server/app/built is not what its sources make (${other.join(", ")}): run \`make server-app\` and commit it`);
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
