// Builds the app: one script, one style sheet and the page that names them. `node build.ts <directory>` writes them there.

import { createHash } from "node:crypto";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import * as esbuild from "esbuild";

export interface Built {
  /** The name of this build, which the page has in its `<meta>` and the server in its answers. */
  app: string;
  files: Map<string, Uint8Array>;
}

export async function build(): Promise<Built> {
  const src = join(import.meta.dirname, "src");
  const { outputFiles } = await esbuild.build({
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
  return { app, files };
}

if (import.meta.main) {
  const out = process.argv[2];
  if (!out) throw new Error("name the directory to write to");
  const { files } = await build();
  await mkdir(out, { recursive: true });
  for (const [name, bytes] of files) {
    await writeFile(join(out, name), bytes);
    console.log(`${name}: ${bytes.length} bytes`);
  }
}
