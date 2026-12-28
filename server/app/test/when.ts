// Where and when the tests are, for Node and for every page: the zone, the language and the time are named here and never taken
// from the machine, so a run says the same on a Mac in New York and on GitHub's Linux, and in a year's time (work item 705).
//
// The time is one at which a test that leans on a day goes wrong: the year has turned in UTC, and west of it is still the evening
// before. `run.ts` loads this file before a test's own, and `browser.ts` has it for a file that is run by itself. Node's own language is
// named by `run.ts`, because Node reads it only as it starts: a file that is run by itself has the machine's there, and `en-US` in its pages.

import { beforeEach } from "node:test";

/** The first is every test's, and `ZONE` names another for a whole run. The second is that of `inEachZone` too. */
export const ZONES = [process.env.ZONE || "UTC", "America/Los_Angeles"] as const;
const NOW = "2027-01-01T02:30:00Z";

export const inSecond = `, in ${ZONES[1]}`;
const twice = new Set<string>();
let running = "";
process.env.TZ = ZONES[0];
beforeEach((test) => {
  running = test.name;
  process.env.TZ = ZONES[running.endsWith(inSecond) ? 1 : 0];
});

/** A test that writes or reads a day: it runs in both zones. The first argument is what makes a test of the others, as `test` does. */
export function inEachZone<Run, More extends unknown[]>(makes: (name: string, run: Run, ...more: More) => unknown, name: string, run: Run, ...more: More): void {
  for (const one of [name, `${name}${inSecond}`]) makes(one, run, ...more);
  twice.add(name);
}

/** The same as what makes a test, for one that runs in both zones and with something else twice as well. */
export const inZones = <Run, More extends unknown[]>(makes: (name: string, run: Run, ...more: More) => unknown) =>
  (name: string, run: Run, ...more: More): void => inEachZone(makes, name, run, ...more);

/** Whether the test that runs is one of those. What makes a test can put the browser before its name. */
export const isInEachZone = (): boolean => running === "" || [...twice].some((name) => running.replace(inSecond, "").endsWith(name));

/** The built server has the machine's time, and what it is asked has to fit that. */
const ahead = process.env.BRIGADE_SERVER ? 0 : Date.parse(NOW) - Date.now();

/** Moves the clock, which goes on from there. It runs in the page as well, so it uses nothing from around it. */
function moves(ahead: number): void {
  // WebKit runs it twice in a window that a page opens.
  if ("isMoved" in Date) return;
  const at = Date.now.bind(Date);
  const now = () => at() + ahead;
  globalThis.Date = new Proxy(Object.assign(Date, { isMoved: true }), {
    construct: (real, given, by) => Reflect.construct(real, given.length > 0 ? given : [now()], by) as object,
    apply: (real) => String(new real(now())),
    get: (real, name) => (name === "now" ? now : Reflect.get(real, name)),
  });
}
if (ahead !== 0) moves(ahead);

/** What a page needs to be there too, and then. */
export const place = () => ({ timezoneId: process.env.TZ!, locale: "en-US" });
export const CLOCK = ahead === 0 ? "" : `(${moves})(${ahead})`;
