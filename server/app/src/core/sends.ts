// What an owner reads at the switch of a tool while changes go there, and how they end it while the tool is off (work item 911). The server says
// which boards there are; the sentences are made here, for each tool by its name alone.

import type { SendsTo, TrialName } from "../shapes.ts";
import { wentStays } from "./files-go.ts";
import { count, tellsOf, type Tells } from "./look.ts";
import { listed } from "./project.ts";
import { namesOf } from "./workspace.ts";

/** So many boards are named in a sentence. Of more there is their number. */
const NAMED = 3;

export const ofSwitch = (tool: TrialName): Tells => tellsOf({ tool });

/** What is added to the switch of a tool: where changes go, and what becomes of them with the tool off. `button`: what ends it on the tool's page. */
export function sendsSaid(boards: readonly Pick<SendsTo, "name">[], isOn: boolean, { tool, board }: Tells, button: string): string | undefined {
  if (boards.length === 0) return undefined;
  const to = boards.length > NAMED ? `${count(boards.length)} ${board}s` : listed(boards.map(({ name }) => name));
  return isOn
    ? `Changes made here go to ${to}. Turned off, they wait, and go there once ${tool} is on again. To end that, first press “${button}” on the page ${tool}.`
    : `What is changed here waits, and goes to ${to} once ${tool} is on again.`;
}

/** The window that ends it: of one board by its name, and of several with a box for each, `ticked` being those that it ends for. */
export function endsSaid(boards: readonly SendsTo[], ticked: readonly SendsTo[], { tool, board }: Tells): { label: string; says: string; stays?: string | undefined; waits?: string; does: string } {
  const stays = wentStays(ticked.reduce((sum, { went = 0 }) => sum + went, 0));
  if (boards.length === 1) {
    return { label: `Stop sending changes to ${boards[0]!.name}?`, says: `What changes here stays here from now on. What went to ${tool} stays there.`, stays, waits: "What waits here does not go there any more.", does: "Stop sending them" };
  }
  return {
    label: `Stop sending changes to which ${board}s?`,
    says: `What changes here stays here from now on, for each ${board} that you tick. What went to ${tool} stays there. What waits here does not go to them any more.`,
    stays,
    does: ticked.length === 0 || ticked.length === boards.length ? "Stop sending them" : `Stop sending them to ${namesOf(ticked, board)}`,
  };
}
