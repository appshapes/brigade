// The files that are added here and go onto the cards of a board of Trello, in trial (work item 788): what a work item says of its own.

import { useEffect, useRef, type ReactNode } from "react";
import { clockOf } from "../core/followed.ts";
import { goesAt, goingOf } from "../core/files-go.ts";
import type { BoardFollowed, ItemWhole } from "../shapes.ts";
import { looksForFollowed } from "./followed.tsx";
import { useFollowed } from "./from-trello.tsx";
import { useTeam } from "./team.tsx";
import { useTrial } from "./timeline.tsx";

/** The board there that a work item's card is on, where it is followed and the reader has it on. */
function useItsBoard(whole: Pick<ItemWhole, "elsewhere" | "kind"> | null | undefined): BoardFollowed | undefined {
  const isOn = useTrial("trello") !== undefined;
  const followed = useFollowed();
  const { board_id } = whole?.elsewhere ?? {};
  return isOn && board_id && !whole?.kind ? followed?.boards.find(({ id, is }) => id === board_id && is === "here") : undefined;
}

/** Whether what is added to a work item goes onto its card. */
export function useGoing(whole: ItemWhole | null | undefined): ReturnType<typeof goingOf> {
  const board = useItsBoard(whole);
  return board && goingOf(board);
}

/** What a work item says of its files and its card. `isAsked`: something other than that all is well, which is said also where no file stands. */
export function useFilesGo(whole: ItemWhole | null | undefined): { says: ReactNode; isAsked: boolean } {
  const { store: { team_ref } } = useTeam();
  const board = useItsBoard(whole);
  const { goes, stays } = board?.files ?? {};
  const its = goes ?? stays;
  const at = its?.items?.find(({ number }) => number === whole?.number) ?? {};
  const lines = board?.files && whole ? goesAt(whole.files ?? [], at, { going: goingOf(board), since: goes?.since, limit: its?.limit, now: Date.now() + clockOf(team_ref) }) : [];
  useHears(whole && its ? `${whole.id} ${(whole.files ?? []).map(({ id, went = "" }) => `${id}${went}`).join(" ")}` : undefined, lines.some(({ key }) => key === "going"));
  if (lines.length === 0 || !whole) return NOTHING;
  const link = whole.elsewhere?.link;
  return {
    isAsked: lines.some(({ key }) => key !== "all"),
    says: (
      <div className="goes quiet small">
        {lines.map(({ key, before, card, after }) => <p key={key}>{before}{card && (link ? <a href={link} target="_blank" rel="noopener noreferrer">{card}</a> : card)}{after}</p>)}
      </div>
    ),
  };
}
const NOTHING = { says: null, isAsked: false };

/** How soon the server has looked at a file that was added or removed. */
const LOOKS = 10_000;
/** What is followed is asked for once a minute. Whoever has just added or removed a file hears of it sooner, and so does whoever sees one on its way. */
function useHears(files: string | undefined, isGoing: boolean): void {
  const had = useRef(files);
  const isNew = files !== undefined && had.current !== undefined && had.current !== files && had.current.split(" ")[0] === files.split(" ")[0];
  useEffect(() => {
    had.current = files;
    if (!isNew) return;
    looksForFollowed();
    const again = setTimeout(looksForFollowed, LOOKS);
    return () => clearTimeout(again);
    // `isNew` is true for the one drawing that has another list of files than the one before.
  }, [files]);
  useEffect(() => {
    if (!isGoing) return;
    const every = setInterval(() => document.hidden || looksForFollowed(), LOOKS);
    return () => clearInterval(every);
  }, [isGoing]);
}
