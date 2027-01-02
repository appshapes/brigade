// Where changes go that are made here, at the switch of the tool, and the window that ends it while the tool is off (work item 911): its own page is
// not there then.

import { useEffect, useRef, useState } from "react";
import { ask, LOADS } from "../core/ask.ts";
import { askOf } from "../core/followed.ts";
import { endsSaid, ofSwitch, sendsSaid } from "../core/sends.ts";
import type { SendsTo, TrialName } from "../shapes.ts";
import { Dialog } from "./dialog.tsx";
import { useFollowed } from "./from-trello.tsx";
import { useAct } from "./in-step.tsx";
import { useTeam } from "./team.tsx";
import { forEach, Ticks } from "./workspace.tsx";

/** What is said at the switch. `stops` asks whether it is to end, which is for an owner with the tool off alone. */
export function SendsThere({ tool, boards, isOn, stops }: { tool: TrialName; boards: readonly SendsTo[]; isOn: boolean; stops: () => void }) {
  const followed = useFollowed();
  // The page of a team that follows several boards, or a whole workspace, has one button for all of them. That of Jira has one for each space.
  const isOne = tool === "jira" || !followed?.is_whole && (followed?.boards.length ?? 1) < 2;
  const says = sendsSaid(boards, isOn, ofSwitch(tool), isOne ? "Stop sending changes…" : "Choose the boards…");
  if (!says) return null;
  return <><span className="small">{says}</span>{!isOn && <button type="button" data-stops aria-haspopup="dialog" onClick={stops}>Stop sending changes…</button>}</>;
}

/** The window. `boards` is what was so when it was asked, which stays what is read in it. `ended`: for these it is over. `again`: it was refused, or
 *  its answer was lost, so what the switch says is read again. */
export function EndsIt({ tool, boards, ended, again, close }: { tool: TrialName; boards: readonly SendsTo[]; ended: (ids: readonly string[]) => void; again: () => void; close: () => void }) {
  const { store: { team_ref } } = useTeam();
  // Whoever presses this has turned all of the tool off.
  const [pressed, setPressed] = useState<readonly string[]>(() => boards.map(({ id }) => id));
  const ticked = boards.filter(({ id }) => pressed.includes(id));
  const { isSent, failed, run } = useAct(() => close());
  const isOne = boards.length === 1;
  const first = useRef<HTMLInputElement>(null);
  useEffect(() => void first.current?.focus(), []);
  const { label, says, stays, waits, does } = endsSaid(boards, ticked, ofSwitch(tool));
  const isBlocked = isSent || ticked.length === 0;
  const ends = () => run(() => forEach(ticked.map(({ id }) => id), async (id) => {
    await ask("write-back", { ...askOf(team_ref, { id, tool: tool === "jira" ? tool : undefined }), is_on: false }, AbortSignal.timeout(LOADS));
    // Where another of them is refused the window stays, and this one is over.
    ended([id]);
  }).catch((error) => {
    again();
    throw error;
  }));
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p>{says}</p>
      {!isOne && <Ticks first={first} rows={boards.map(({ id, name }) => ({ id, name, says: "", isTicked: pressed.includes(id), tick: () => setPressed((was) => (was.includes(id) ? was.filter((one) => one !== id) : [...was, id])) }))} />}
      {stays && <p>{stays}</p>}
      {waits && <p>{waits}</p>}
      {failed && <p role="alert">{failed}</p>}
      <div className={isOne ? "acts" : "acts stay"}>
        <button type="button" autoFocus={isOne} onClick={close}>Leave it as it is</button>
        <button type="button" className="first" aria-disabled={isBlocked} onClick={() => isBlocked || void ends()}>{does}</button>
      </div>
    </Dialog>
  );
}
