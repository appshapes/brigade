// Runs every test once in each browser: `npm test`, or `npm test -- test/look.test.ts` for that file alone. One browser after the
// other, because most files open one for all their tests. `BROWSERS=chromium`, as CI has it, is one run.

import { spawnSync } from "node:child_process";
import { BROWSERS } from "./browser.ts";

const files = process.argv.length > 2 ? process.argv.slice(2) : ["test/**/*.test.ts"];
const failed = BROWSERS.filter((name) => {
  console.log(`\n${name}`);
  const { status } = spawnSync(process.execPath, ["--test", "--test-concurrency=3", "--test-timeout=180000", "--test-force-exit", ...files], {
    stdio: "inherit",
    env: { ...process.env, BROWSERS: name },
  });
  return status !== 0;
});
if (BROWSERS.length === 0 || failed.length > 0) {
  console.error(failed.length > 0 ? `\nfailed in ${failed.join(" and ")}` : `\nno browser is named ${process.env.BROWSERS}`);
  process.exit(1);
}
process.exit(0);
