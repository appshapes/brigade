// The cards that were archived on a board of another tool before it came here: they stay there until an owner has them brought too (work
// item 768).

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ask, LOADS } from "../core/ask.ts";
import { archivedAsked, archivedSaid } from "../core/archived.ts";
import { askOf, isBringingArchived, isNotBringingArchived } from "../core/followed.ts";
import { isCut } from "../core/in-step.ts";
import type { BoardFollowed } from "../shapes.ts";
import { Dialog } from "./dialog.tsx";
import { useAct } from "./in-step.tsx";
import { Icon } from "./icons.tsx";
import { useTeam } from "./team.tsx";

/** The one line for them among what did not come. */
export function Archived({ board, isYours, isOne }: { board: BoardFollowed; isYours: boolean; /** No other board is here. */ isOne: boolean }) {
  const [asks, setAsks] = useState(false);
  const { title, says, isMoving } = archivedSaid(board, isYours, isOne);
  const many = board.archived?.can_come ?? 0;
  const canBring = isYours && many > 0 && !isMoving && !board.paused && !isCut(board);
  // They can be on their way by a press in another tab.
  useEffect(() => void (canBring || setAsks(false)), [canBring]);
  // The button that opened the question goes with the press, and the focus would go with it.
  const line = useRef<HTMLSpanElement>(null);
  const had = useRef(false);
  useEffect(() => {
    if (had.current && !asks && !canBring && document.activeElement === document.body) line.current!.focus({ preventScroll: true });
    had.current = asks || canBring && had.current;
  }, [asks, canBring]);
  // Once the last of them is here the line itself goes, and whoever was on it goes on at the head of the page.
  useLayoutEffect(() => () => {
    if (line.current?.contains(document.activeElement)) line.current.closest(".page")?.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true });
  }, []);
  return (
    <li>
      <div className={isMoving ? "room archived is-moving" : "room archived"}>
        <Icon is={isMoving ? "waits" : "page"} />
        <span className="change" ref={line} tabIndex={-1}><span className="title">{title}</span><span className="quiet small">{says}</span></span>
        {canBring && <button type="button" aria-haspopup="dialog" onClick={() => setAsks(true)}>{many === 1 && board.archived?.there === 1 ? "Bring it too…" : "Bring them too…"}</button>}
      </div>
      {asks && canBring && <Brings board={board} many={many} close={() => setAsks(false)} />}
    </li>
  );
}

function Brings({ board, many, close }: { board: BoardFollowed; many: number; close: () => void }) {
  const { store, store: { team_ref } } = useTeam();
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const { asks, comes, stays, after, not, yes } = archivedAsked(board, store.shown?.team_name ?? "the team");
  const brings = async () => {
    // Said before it is asked: the answer can be lost, and they come all the same.
    isBringingArchived(team_ref, board);
    try {
      await ask("bring-archived", { ...askOf(team_ref, board), cards: many }, AbortSignal.timeout(LOADS));
    } catch (error) {
      isNotBringingArchived(team_ref, board.id, error);
      throw error;
    }
  };
  return (
    <Dialog label={asks} close={close}>
      <h2>{asks}</h2>
      <p>{comes}</p>
      {stays && <p><b>{stays[0]}</b> {stays[1]}</p>}
      <p>{after}</p>
      {failed && <p role="alert">{failed}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>{not}</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={() => void run(brings)}>{yes}</button>
      </div>
    </Dialog>
  );
}
