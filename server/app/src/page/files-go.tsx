// The files that are added here and go onto the cards of a board of Trello, in trial (work item 788): what a work item says of its own.

import { useEffect, useRef, type ReactNode } from "react";
import { clockOf } from "../core/followed.ts";
import { goesAt, goingOf, isOnCard, removes } from "../core/files-go.ts";
import type { BoardFile, BoardFollowed, FileGoesAt, ItemWhole } from "../shapes.ts";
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

/** What the server says of the files of one work item. */
const atOf = (board: BoardFollowed | undefined, number: number | undefined): Partial<FileGoesAt> => {
  const { goes, stays } = board?.files ?? {};
  return (goes ?? stays)?.items?.find((one) => one.number === number) ?? {};
};

/** What there is to say of one file and its card: what the button does that removes it, and whether it is there where what changes here goes there. */
export function useCard(whole: ItemWhole | null | undefined): { removal: (file: BoardFile) => string; isThere: (file: BoardFile) => boolean } {
  const board = useItsBoard(whole);
  const { off } = atOf(board, whole?.number);
  return { removal: (file) => removes(file, board, off), isThere: (file) => !!board && !!goingOf(board) && isOnCard(file, off) };
}

/** What a work item says of its files and its card. `isAsked`: something other than that all is well, which is said also where no file stands. */
export function useFilesGo(whole: ItemWhole | null | undefined): { says: ReactNode; isAsked: boolean } {
  const { store: { team_ref } } = useTeam();
  const isOn = (useFollowed()?.boards.length ?? 0) > 0;
  const board = useItsBoard(whole);
  const { goes, stays } = board?.files ?? {};
  const its = goes ?? stays;
  const at = atOf(board, whole?.number);
  const held = board?.cut?.is === "closed" ? `${board.name} is open again` : board?.paused ? `${board.name} goes on` : undefined;
  const lines = board?.files && whole ? goesAt(whole.files ?? [], at, { going: goingOf(board), since: goes?.since, limit: its?.limit, judged: its?.at, held, now: Date.now() + clockOf(team_ref), isAlong: goes?.along?.includes(whole.number) }) : [];
  // One that gets its card is asked for too: its files go then.
  useHears(whole && (its || (isOn && !whole.elsewhere)) ? `${whole.id} ${whole.elsewhere?.id ?? ""} ${(whole.files ?? []).map(({ id, went = "" }) => `${id}${went}`).join(" ")}` : undefined, lines.some(({ key }) => key === "going"));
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
