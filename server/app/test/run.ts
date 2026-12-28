// Runs every test once in each browser: `npm test`, or `npm test -- test/look.test.ts` for that file alone. One browser after the
// other, because most files open one for all their tests. `BROWSERS=chromium`, as CI has it, is one run.

import { spawnSync } from "node:child_process";
import { BROWSERS, KINDS } from "./browser.ts";

const [flags, files] = [process.argv.slice(2).filter((one) => one.startsWith("-")), process.argv.slice(2).filter((one) => !one.startsWith("-"))];
const unknown = process.env.BROWSERS?.split(",").filter((name) => name && !(name in KINDS)) ?? [];
if (unknown.length > 0) {
  console.error(`no browser is named ${unknown.join(" or ")}`);
  process.exit(1);
}
const failed = BROWSERS.filter((name) => {
  console.log(`\n${name}`);
  const { status } = spawnSync(process.execPath, ["--test", "--import=./test/when.ts", "--test-concurrency=3", "--test-timeout=180000", "--test-force-exit", ...flags, ...(files.length > 0 ? files : ["test/**/*.test.ts"])], {
    stdio: "inherit",
    // Node takes its language from here alone, and only as it starts.
    env: { ...process.env, LC_ALL: "en_US.UTF-8", BROWSERS: name },
  });
  return status !== 0;
});
if (failed.length > 0) {
  console.error(`\nfailed in ${failed.join(" and ")}`);
  process.exit(1);
}
process.exit(0);
